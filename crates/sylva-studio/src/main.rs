//! `sylva-studio`: a window for looking at plants and changing their recipes, made with `egui` and `wgpu`.
//! docs/06-interactive-studio-ui.md lists what it can do. `--snapshot` draws the window into a file, `--mcp` serves AI agents
//! (an older and smaller server than `sylva mcp`).

mod fields;
mod photo;

use anyhow::{Context, Result};
use clap::Parser;
use egui::{Color32, Pos2, Rect, RichText, Stroke, Vec2 as EguiVec2};
use glam::Vec3;
use image::RgbaImage;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;
use sylva_core::{EditOp, GeneratedAsset, LeafShape, Season, SpeciesRecipe, StyleProfile, TargetProfile};
use sylva_growth::grow_plant;
use sylva_mesh::{mesh_plant, MeshOptions};
use sylva_render::{Camera, DiagMode, GpuAsset, RenderSceneSettings, Representation, SylvaRenderer, ViewportTarget};
use sylva_species::{list_builtin_ids, load_builtin, load_from_path_or_id};
use sylva_usd::{export_asset_with_options, ExportOptions};

#[derive(Clone, Copy, Debug, Eq, PartialEq, clap::ValueEnum)]
enum StudioMode {
    Quick,
    Graph,
    /// Every field of the recipe, and a reference photo if there is one.
    Fields,
    #[value(name = "leaf_lab")]
    LeafLab,
    Sculpt,
    #[value(name = "seed_carousel", alias = "seeds")]
    SeedCarousel,
    #[value(name = "usd_export", alias = "usd")]
    UsdExport,
}

impl StudioMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Quick => "quick",
            Self::Graph => "graph",
            Self::Fields => "fields",
            Self::LeafLab => "leaf_lab",
            Self::Sculpt => "sculpt",
            Self::SeedCarousel => "seed_carousel",
            Self::UsdExport => "usd_export",
        }
    }
}

#[derive(Parser)]
#[command(name = "sylva-studio", about = "Interactive Sylva procedural foliage studio")]
struct Args {
    /// Initial built-in species ID.
    #[arg(long, default_value = "english_oak")]
    species: String,
    /// Load a custom `.toml` recipe file from disk.
    #[arg(long)]
    recipe: Option<PathBuf>,
    /// Render the actual egui UI + live wgpu viewport headlessly to PNG and exit.
    #[arg(long)]
    snapshot: Option<PathBuf>,
    /// UI mode for startup / `--snapshot`: `quick`, `graph`, `fields`, `leaf_lab`, `sculpt`, `seed_carousel` (`seeds`), `usd_export` (`usd`).
    #[arg(long, value_enum, default_value_t = StudioMode::Quick)]
    mode: StudioMode,
    /// Run as a stdio JSON-RPC 2.0 MCP server for AI-assisted foliage authoring.
    #[arg(long)]
    mcp: bool,
    /// Folder with reference photos (JPEG or PNG) to show beside the plant. Default: `target/inputs/photos/<species>`.
    #[arg(long)]
    photos: Option<PathBuf>,
    /// Start with this level of detail: `full`, `LOD0` to `LOD3` or `impostor`.
    #[arg(long, default_value = "full")]
    level: String,
    /// Start with this wind, in metres per second as in the four buttons: 0, 2.5, 9 or 19.
    #[arg(long, default_value_t = 0.0)]
    wind: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum UiMode {
    Quick,
    Graph,
    Fields,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DrawerTab {
    EditStack,
    SeedCarousel,
    UsdExport,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WindPreset {
    Calm,
    Breeze,
    Gust,
    Storm,
}

impl WindPreset {
    /// Metres per second: the middles of Beaufort 2, 5 and 8.
    fn speed(self) -> f32 {
        match self {
            WindPreset::Calm => 0.0,
            WindPreset::Breeze => 2.5,
            WindPreset::Gust => 9.0,
            WindPreset::Storm => 19.0,
        }
    }
    fn label(self) -> &'static str {
        match self {
            WindPreset::Calm => "Calm",
            WindPreset::Breeze => "Breeze",
            WindPreset::Gust => "Gust",
            WindPreset::Storm => "Storm",
        }
    }
}

struct BuildRequest {
    rev: u64,
    recipe: SpeciesRecipe,
    seed: u64,
    age: f32,
    season: Season,
    density: f32,
    style: StyleProfile,
    draft: bool,
    auto_frame: bool,
    compute_carousel: bool,
    carousel_only: bool,
    carousel_seeds: [u64; 6],
}

#[derive(Clone, Default)]
struct SeedThumb {
    segs: Vec<([f32; 2], [f32; 2], f32)>,
    dots: Vec<[f32; 2]>,
}

fn build_seed_thumb(graph: &sylva_core::PlantGraph) -> SeedThumb {
    let mut bmin_x = f32::INFINITY;
    let mut bmax_x = f32::NEG_INFINITY;
    let mut bmin_y = 0.0f32;
    let mut bmax_y = 0.25f32;
    for i in 0..graph.branches.len() {
        if graph.branches.severed.get(i).copied().unwrap_or(false) { continue; }
        for p in graph.branches.points(sylva_core::BranchId(i as u32)) {
            bmin_x = bmin_x.min(p.x);
            bmax_x = bmax_x.max(p.x);
            bmin_y = bmin_y.min(p.y);
            bmax_y = bmax_y.max(p.y);
        }
    }
    for &p in &graph.organs.position {
        bmin_x = bmin_x.min(p.x);
        bmax_x = bmax_x.max(p.x);
        bmin_y = bmin_y.min(p.y);
        bmax_y = bmax_y.max(p.y);
    }
    if !bmin_x.is_finite() {
        return SeedThumb::default();
    }
    let cx = (bmin_x + bmax_x) * 0.5;
    let span = (bmax_x - bmin_x).max(bmax_y - bmin_y).max(0.5);
    let proj = |p: Vec3| -> [f32; 2] {
        [
            0.5 + (p.x - cx) / (span * 1.12),
            1.0 - (p.y - bmin_y) / (span * 1.12),
        ]
    };
    let mut segs = Vec::new();
    for i in 0..graph.branches.len() {
        if graph.branches.severed.get(i).copied().unwrap_or(false) { continue; }
        let order = graph.branches.order[i];
        if order > 2 { continue; }
        let pts = graph.branches.points(sylva_core::BranchId(i as u32));
        let rads = graph.branches.radii(sylva_core::BranchId(i as u32));
        let step = (pts.len() / 6).max(1);
        let mut prev = pts.first().copied();
        for k in (step..pts.len()).step_by(step) {
            if let Some(a) = prev {
                let b = pts[k];
                let r = rads.get(k).copied().unwrap_or(0.01);
                let w = if order == 0 {
                    (1.4 + r * 3.0).clamp(1.8, 3.8)
                } else if order == 1 {
                    (0.9 + r * 2.5).clamp(1.0, 2.2)
                } else {
                    0.75
                };
                segs.push((proj(a), proj(b), w));
                prev = Some(b);
            }
        }
    }
    let mut dots = Vec::new();
    let dstep = (graph.organs.len() / 90).max(1);
    for oi in (0..graph.organs.len()).step_by(dstep) {
        dots.push(proj(graph.organs.position[oi]));
    }
    SeedThumb { segs, dots }
}

/// Seeds, their instance count and height, and their thumbnails.
type Carousel = ([u64; 6], [(usize, f32); 6], Vec<SeedThumb>);

struct BuildResult {
    rev: u64,
    draft: bool,
    auto_frame: bool,
    asset: Option<GeneratedAsset>,
    carousel: Option<Carousel>,
}

struct ExportRequest {
    asset: GeneratedAsset,
    recipe: SpeciesRecipe,
    seed: u64,
    age: f32,
    season: Season,
    density: f32,
    style: StyleProfile,
    is_draft: bool,
    out_dir: PathBuf,
    target: TargetProfile,
    write_usdz: bool,
    include_impostor: bool,
    tex_res: u32,
    write_sync_marker: bool,
    rev: u64,
}

struct StudioState {
    species_ids: Vec<&'static str>,
    species_labels: Vec<(String, String)>,
    species_idx: usize,
    ui_mode: UiMode,
    drawer_tab: DrawerTab,
    show_right_panel: bool,
    show_bottom_drawer: bool,
    scissor_active: bool,
    scissor_cut_y: f32,
    spawn_regrowth: bool,
    emit_debris: bool,
    selected_dag_node: usize,
    proto_lab_idx: usize,
    lock_leaf_aspect: bool,
    diag_mode: DiagMode,
    wind_preset: WindPreset,
    /// The form of the plant to show, if it has it.
    level: Representation,
    fields: fields::Fields,
    /// A value of the field tree is being dragged.
    fields_dragging: bool,
    photo: photo::Photo,
    seed: u64,
    age: f32,
    season: Season,
    canopy_density: f32,
    style: StyleProfile,
    target: TargetProfile,
    export_tex_res: u32,
    write_usdz: bool,
    include_impostor: bool,
    sun_azimuth: f32,
    sun_elevation: f32,
    show_mannequin: bool,
    show_ground: bool,
    orbit_yaw: f32,
    orbit_pitch: f32,
    orbit_dist: f32,
    pan_offset: Vec3,
    status_msg: String,
    export_dir: String,
    usdchecker_log: String,
    rev: u64,
    last_applied_rev: u64,
    export_seq: u64,
    pending_build: bool,
    pending_export: bool,
    current_draft: bool,
    undo_stack: Vec<SpeciesRecipe>,
    redo_stack: Vec<SpeciesRecipe>,
    pre_drag_recipe: Option<SpeciesRecipe>,
    last_vp_size: EguiVec2,
    last_lab_size: EguiVec2,
    lab_cam_dist: f32,
    lab_cam_fov_deg: f32,
    lab_yaw: f32,
    lab_pitch: f32,
    lab_zoom: f32,
    last_asset: GeneratedAsset,
    recipe: SpeciesRecipe,
    recipe_path: Option<PathBuf>,
    saved_recipe_toml: String,
    dirty: bool,
    last_checked_sig: Option<u64>,
    show_hotkeys: bool,
    carousel_seeds: [u64; 6],
    carousel_stats: [(usize, f32); 6],
    carousel_thumbs: Vec<SeedThumb>,
    carousel_dirty: bool,
}

impl StudioState {
    fn new(recipe: SpeciesRecipe, initial_mode: &str) -> Self {
        let species_ids = list_builtin_ids();
        let species_labels: Vec<(String, String)> = species_ids
            .iter()
            .map(|&id| {
                load_builtin(id)
                    .map(|r| (r.family, r.display_name))
                    .unwrap_or_else(|_| ("other".into(), id.into()))
            })
            .collect();
        let species_idx = species_ids.iter().position(|&s| s == recipe.id).unwrap_or(0);
        let seed = recipe.default_seed;
        let age = recipe.age;
        let season = recipe.season;
        let canopy_density = recipe.foliage.canopy_density;
        let style = recipe.style;
        let target = recipe.target;
        let asset = generate_sync(&recipe, seed, age, season, canopy_density, style, false);
        let carousel_seeds = [seed, seed + 17, seed + 101, seed + 307, seed + 773, seed + 1231];
        let mut carousel_stats = [(0, 0.0); 6];
        carousel_stats[0] = (asset.organs().len(), asset.graph.height());
        let mut carousel_thumbs = vec![SeedThumb::default(); 6];
        carousel_thumbs[0] = build_seed_thumb(&asset.graph);

        let (ui_mode, show_right, show_bottom, scissor_active, drawer_tab) = match initial_mode {
            "graph" => (UiMode::Graph, true, true, false, DrawerTab::EditStack),
            "fields" => (UiMode::Fields, false, false, false, DrawerTab::EditStack),
            "leaf_lab" => (UiMode::Quick, true, false, false, DrawerTab::SeedCarousel),
            "sculpt" => (UiMode::Quick, true, true, true, DrawerTab::EditStack),
            "seed_carousel" | "seeds" => (UiMode::Quick, false, true, false, DrawerTab::SeedCarousel),
            "usd_export" | "usd" => (UiMode::Quick, false, true, false, DrawerTab::UsdExport),
            _ => (UiMode::Quick, false, false, false, DrawerTab::SeedCarousel),
        };

        let mut s = Self {
            species_ids,
            species_labels,
            species_idx,
            ui_mode,
            drawer_tab,
            show_right_panel: show_right,
            show_bottom_drawer: show_bottom,
            scissor_active,
            scissor_cut_y: 0.44,
            spawn_regrowth: true,
            emit_debris: true,
            selected_dag_node: 2,
            proto_lab_idx: 0,
            lock_leaf_aspect: true,
            diag_mode: DiagMode::PbrSss,
            wind_preset: WindPreset::Calm,
            level: Representation::Instanced,
            fields: fields::Fields::default(),
            fields_dragging: false,
            photo: photo::Photo::default(),
            seed,
            age,
            season,
            canopy_density,
            style,
            target,
            export_tex_res: 4096,
            write_usdz: false,
            include_impostor: sylva_core::impostor_recommended(&recipe, asset.drawn_height()),
            sun_azimuth: 42.0,
            sun_elevation: 44.0,
            show_mannequin: true,
            show_ground: true,
            orbit_yaw: 0.72,
            orbit_pitch: 0.14,
            orbit_dist: 12.0,
            pan_offset: Vec3::ZERO,
            status_msg: "Ready (Preview: 512px | Export: 4K)".into(),
            export_dir: std::env::var("SYLVA_OUT_DIR").unwrap_or_else(|_| "out".into()),
            usdchecker_log: "Not run yet".into(),
            rev: 1,
            last_applied_rev: 1,
            export_seq: 0,
            pending_build: false,
            pending_export: false,
            current_draft: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pre_drag_recipe: None,
            last_vp_size: EguiVec2::new(867.0, 655.0),
            last_lab_size: EguiVec2::new(280.0, 208.0),
            lab_cam_dist: 1.35,
            lab_cam_fov_deg: 38.0,
            lab_yaw: 0.71,
            lab_pitch: 0.36,
            lab_zoom: 1.0,
            saved_recipe_toml: recipe.to_toml().unwrap_or_default(),
            last_asset: asset,
            recipe,
            recipe_path: None,
            dirty: false,
            last_checked_sig: None,
            show_hotkeys: false,
            carousel_seeds,
            carousel_stats,
            carousel_thumbs,
            carousel_dirty: true,
        };
        s.frame_camera();
        s
    }

    fn start_with(&mut self, args: &Args) -> Result<()> {
        self.level = match args.level.to_ascii_lowercase().as_str() {
            "full" => Representation::Instanced,
            "impostor" => Representation::Impostor,
            other => Representation::Lod(other.strip_prefix("lod").and_then(|n| n.parse().ok()).context("--level must be full, LOD0 to LOD3 or impostor")?),
        };
        let winds = [WindPreset::Calm, WindPreset::Breeze, WindPreset::Gust, WindPreset::Storm];
        self.wind_preset = winds.into_iter().find(|w| w.speed() == args.wind).context("--wind must be 0, 2.5, 9 or 19")?;
        self.photo.folder = args.photos.clone();
        self.photo.look_for(&self.recipe.id);
        self.photo.show = !self.photo.files.is_empty() && matches!(args.mode, StudioMode::Fields);
        Ok(())
    }

    fn frame_camera(&mut self) {
        let h = self.last_asset.graph.height().max(0.15);
        let r = ((self.last_asset.graph.bounds_max.x - self.last_asset.graph.bounds_min.x)
            .max(self.last_asset.graph.bounds_max.z - self.last_asset.graph.bounds_min.z)
            * 0.5)
            .max(0.15);
        let ref_h = if h < 0.70 { h.max(0.50) } else { h.max(1.85) };
        self.orbit_dist = (ref_h * 0.96).max(r * 1.75) * 2.45;
        self.orbit_yaw = 0.72;
        self.orbit_pitch = 0.15;
        self.pan_offset = Vec3::ZERO;
    }

    fn camera(&self) -> Camera {
        let h = self.last_asset.graph.height().max(0.15);
        let target = Vec3::new(0.0, self.last_asset.graph.bounds_min.y.max(-0.05) + h * 0.48, 0.0) + self.pan_offset;
        let d = self.orbit_dist;
        let eye = target
            + Vec3::new(
                self.orbit_pitch.cos() * self.orbit_yaw.sin(),
                self.orbit_pitch.sin(),
                self.orbit_pitch.cos() * self.orbit_yaw.cos(),
            ) * d;
        Camera {
            eye,
            target,
            fov_y_deg: 40.0,
        }
    }

    fn scene_settings(&self, time_s: f32) -> RenderSceneSettings {
        RenderSceneSettings {
            sun_azimuth_deg: self.sun_azimuth,
            sun_elevation_deg: self.sun_elevation,
            sun_intensity: 2.8,
            show_mannequin: self.show_mannequin,
            show_ground: self.show_ground,
            hide_foliage: self.diag_mode == DiagMode::BranchOrderSkel,
            wind_time: time_s,
            wind_speed: self.wind_preset.speed(),
            diag_mode: self.diag_mode,
            dark_backdrop: false,
            representation: self.shown_level(),
            ..Default::default()
        }
    }

    /// The chosen level, or the full plant where there is none: drafts have no levels.
    fn shown_level(&self) -> Representation {
        let lods = self.last_asset.lods.as_ref();
        let has = match self.level {
            Representation::Instanced => true,
            Representation::Lod(i) => lods.is_some_and(|l| i < l.levels.len()),
            Representation::Impostor => lods.is_some_and(|l| l.impostor_atlas.is_some()),
        };
        if has { self.level } else { Representation::Instanced }
    }

    /// Takes over a recipe whose fields were edited.
    fn apply_fields(&mut self, next: SpeciesRecipe, dragging: bool, act: &mut UiActions) {
        if dragging {
            self.begin_drag_snapshot();
        } else if self.pre_drag_recipe.is_some() {
            self.commit_drag_snapshot();
        } else {
            self.push_undo();
        }
        let before = self.pre_drag_recipe.take();
        self.recipe = next;
        self.sync_ui_from_recipe();
        self.pre_drag_recipe = before;
        self.fields_dragging = dragging;
        self.mark_carousel_dirty();
        self.refresh_dirty();
        if dragging { act.changed_draft = true } else { act.changed_hero = true }
    }

    fn save(&mut self) {
        let path = self.recipe_path.clone().unwrap_or_else(|| {
            PathBuf::from(std::env::var("SYLVA_RECIPE_DIR").unwrap_or_else(|_| "out".into())).join(format!("{}.toml", self.recipe.id))
        });
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let kept = fields::keep_comments(&old, &self.recipe);
        let lost = kept.is_none() && old.contains('#');
        let saved = self.recipe.to_toml().map_err(|e| e.to_string()).and_then(|plain| {
            std::fs::write(&path, kept.as_ref().unwrap_or(&plain)).map_err(|e| e.to_string())?;
            Ok(plain)
        });
        match saved {
            Ok(plain) => {
                self.status_msg = format!("Saved recipe -> {}{}", path.display(), if lost { " (without the comments it had)" } else { "" });
                self.recipe_path = Some(path);
                self.saved_recipe_toml = plain;
                self.dirty = false;
            }
            Err(e) => self.status_msg = format!("Save failed: {e}"),
        }
    }

    fn export_sig(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.recipe.to_toml().unwrap_or_default().hash(&mut h);
        (self.target as u8).hash(&mut h);
        self.export_tex_res.hash(&mut h);
        self.write_usdz.hash(&mut h);
        self.include_impostor.hash(&mut h);
        h.finish()
    }

    fn refresh_dirty(&mut self) {
        self.dirty = self.recipe.to_toml().ok().as_deref() != Some(self.saved_recipe_toml.as_str());
        if self.usdchecker_log.starts_with("PASS")
            && self.last_checked_sig.is_some_and(|sig| sig != self.export_sig())
        {
            self.usdchecker_log = "Stale — re-run usdchecker after changes".into();
        }
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.recipe.clone());
        if self.undo_stack.len() > 40 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn begin_drag_snapshot(&mut self) {
        if self.pre_drag_recipe.is_none() {
            self.pre_drag_recipe = Some(self.recipe.clone());
        }
    }

    fn commit_drag_snapshot(&mut self) {
        if let Some(prev) = self.pre_drag_recipe.take() {
            self.undo_stack.push(prev);
            if self.undo_stack.len() > 40 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
            self.refresh_dirty();
        }
    }

    fn reference_height(&self) -> f32 {
        if self.last_asset.graph.unpruned_height > 0.1 {
            self.last_asset.graph.unpruned_height
        } else {
            self.last_asset.graph.height().max(0.5)
        }
    }

    fn scissor_cut_y_world(&self) -> f32 {
        self.last_asset.graph.bounds_min.y + self.reference_height() * self.scissor_cut_y
    }

    fn mark_carousel_dirty(&mut self) {
        let sd0 = self.seed;
        self.carousel_seeds = [sd0, sd0 + 17, sd0 + 101, sd0 + 307, sd0 + 773, sd0 + 1231];
        self.carousel_dirty = true;
    }

    fn apply_lab_orbit(&self, base: &Camera) -> Camera {
        let base_dist = (base.eye - base.target).length().max(0.32);
        let d = (base_dist * self.lab_zoom).clamp(0.24, 6.0);
        let dir = Vec3::new(
            self.lab_pitch.cos() * self.lab_yaw.sin(),
            self.lab_pitch.sin(),
            self.lab_pitch.cos() * self.lab_yaw.cos(),
        );
        Camera {
            eye: base.target + dir * d,
            target: base.target,
            fov_y_deg: base.fov_y_deg,
        }
    }

    fn sync_ui_from_recipe(&mut self) {
        let seed_or_sp_changed = self.seed != self.recipe.default_seed
            || self.species_ids.get(self.species_idx).copied() != Some(self.recipe.id.as_str());
        self.seed = self.recipe.default_seed;
        self.age = self.recipe.age;
        self.season = self.recipe.season;
        self.canopy_density = self.recipe.foliage.canopy_density;
        self.style = self.recipe.style;
        self.target = self.recipe.target;
        self.species_idx = self
            .species_ids
            .iter()
            .position(|&s| s == self.recipe.id)
            .unwrap_or(self.species_idx);
        self.include_impostor = sylva_core::impostor_recommended(&self.recipe, self.recipe.growth.height);
        self.pre_drag_recipe = None;
        self.proto_lab_idx = 0;
        if let Some(EditOp::PrunePlane { t, .. }) = self.recipe.edits.iter().rev().find(|e| matches!(e, EditOp::PrunePlane { .. })) {
            self.scissor_cut_y = *t;
        }
        if seed_or_sp_changed {
            self.mark_carousel_dirty();
        }
        self.photo.look_for(&self.recipe.id);
    }
}

fn fmt_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn generate_sync(
    recipe: &SpeciesRecipe,
    seed: u64,
    age: f32,
    season: Season,
    density: f32,
    style: StyleProfile,
    draft: bool,
) -> GeneratedAsset {
    let mut r = recipe.individual(seed);
    r.age = age;
    r.season = season;
    r.foliage.canopy_density = density;
    r.style = style;
    let t0 = Instant::now();
    let g = grow_plant(&r, seed, age, season);
    let gms = t0.elapsed().as_secs_f32() * 1000.0;
    mesh_plant(
        g,
        &r,
        season,
        if draft { MeshOptions::DRAFT } else { MeshOptions::HERO },
        gms,
    )
}

#[derive(Default)]
struct UiActions {
    changed_draft: bool,
    changed_hero: bool,
    auto_frame: bool,
    export_clicked: bool,
    sync_usdview: bool,
    run_usdchecker: bool,
}

/// A slider that leaves a value outside its range alone until someone moves it. The usual one would change the plant by being drawn.
fn slider<N: egui::emath::Numeric>(value: &mut N, range: std::ops::RangeInclusive<N>) -> egui::Slider<'_> {
    egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits)
}

fn lab_viewport_height(panel_w: f32, show_bottom_drawer: bool) -> f32 {
    if show_bottom_drawer {
        (panel_w * 0.36).clamp(92.0, 108.0)
    } else {
        (panel_w * 0.52).clamp(124.0, 154.0)
    }
}

fn draw_studio_ui(
    root_ui: &mut egui::Ui,
    state: &mut StudioState,
    vp_tex_id: egui::TextureId,
    lab_tex_id: Option<egui::TextureId>,
) -> UiActions {
    let mut act = UiActions::default();

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(24, 28, 33);
    visuals.panel_fill = Color32::from_rgb(26, 31, 36);
    visuals.override_text_color = Some(Color32::from_rgb(225, 232, 230));
    root_ui.ctx().set_visuals(visuals);

    // Keyboard hotkeys (guarded against focused text fields AND Cmd/Ctrl/Alt modifiers!)
    let ctx = root_ui.ctx().clone();
    let wants_kb = ctx.egui_wants_keyboard_input();
    let has_mod = ctx.input(|i| i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt);
    if ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::S)) && !wants_kb {
        state.save();
    }
    if ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl) && !i.modifiers.shift && i.key_pressed(egui::Key::Z)) && !wants_kb
        && let Some(prev) = state.undo_stack.pop() {
            let sp_changed = prev.id != state.recipe.id;
            state.redo_stack.push(state.recipe.clone());
            state.recipe = prev;
            state.refresh_dirty();
            state.sync_ui_from_recipe();
            act.changed_hero = true;
            if sp_changed { act.auto_frame = true; }
        }
    if ctx.input(|i| {
        (i.modifiers.command || i.modifiers.ctrl)
            && ((i.modifiers.shift && i.key_pressed(egui::Key::Z)) || (!i.modifiers.shift && i.key_pressed(egui::Key::Y)))
    }) && !wants_kb
        && let Some(next) = state.redo_stack.pop() {
            let sp_changed = next.id != state.recipe.id;
            state.undo_stack.push(state.recipe.clone());
            state.recipe = next;
            state.refresh_dirty();
            state.sync_ui_from_recipe();
            act.changed_hero = true;
            if sp_changed { act.auto_frame = true; }
        }
    if !wants_kb && !has_mod {
        if ctx.input(|i| i.key_pressed(egui::Key::F)) {
            state.frame_camera();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::G)) {
            state.show_ground = !state.show_ground;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::M)) {
            state.show_mannequin = !state.show_mannequin;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::R)) {
            state.push_undo();
            state.seed = sylva_core::splitmix64(state.seed.wrapping_add(1337)) % 99_999;
            state.recipe.default_seed = state.seed;
            state.mark_carousel_dirty();
            act.changed_hero = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            state.wind_preset = match state.wind_preset {
                WindPreset::Calm => WindPreset::Breeze,
                WindPreset::Breeze => WindPreset::Gust,
                WindPreset::Gust => WindPreset::Storm,
                WindPreset::Storm => WindPreset::Calm,
            };
        }
        for (k, s) in [
            (egui::Key::Num1, Season::Spring),
            (egui::Key::Num2, Season::Summer),
            (egui::Key::Num3, Season::Autumn),
            (egui::Key::Num4, Season::Winter),
        ] {
            if ctx.input(|i| i.key_pressed(k)) {
                state.push_undo();
                state.season = s;
                state.recipe.season = s;
                state.mark_carousel_dirty();
                act.changed_hero = true;
            }
        }
    }
    if ctx.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::E)) && !wants_kb {
        act.export_clicked = true;
    }

    // Top toolbar
    egui::Panel::top("toolbar").exact_size(40.0).show(root_ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("SYLVA STUDIO").strong().color(Color32::from_rgb(132, 206, 126)).size(14.0));
            ui.separator();
            ui.selectable_value(&mut state.ui_mode, UiMode::Quick, "Quick").on_hover_text("Quick preset authoring mode");
            ui.selectable_value(&mut state.ui_mode, UiMode::Graph, "Graph DAG").on_hover_text("The steps from root to leaf, and the main numbers of each");
            ui.selectable_value(&mut state.ui_mode, UiMode::Fields, "All fields").on_hover_text("Every field of the recipe, and its text");
            ui.separator();
            for (m, lbl, tip) in [
                (DiagMode::PbrSss, "PBR", "PBR + Backlit SSS shaded view"),
                (DiagMode::WireframeDensity, "Wire", "Wireframe / triangle density heatmap"),
                (DiagMode::PrototypeClusters, "Proto", "Synthetic Silviculture prototype IDs"),
                (DiagMode::BranchOrderSkel, "Skel", "Branch order + UsdSkel bone hierarchy"),
                (DiagMode::VoxelLightOcclusion, "Light", "Voxel light / occlusion_rank pruning field"),
            ] {
                ui.selectable_value(&mut state.diag_mode, m, lbl).on_hover_text(tip);
            }
            ui.separator();
            let prev_scissor = state.scissor_active;
            ui.toggle_value(&mut state.scissor_active, "Scissor").on_hover_text("Toggle 3D Prune Plane sculpting overlay");
            if state.scissor_active && !prev_scissor {
                state.show_bottom_drawer = true;
                state.drawer_tab = DrawerTab::EditStack;
            }
            ui.toggle_value(&mut state.show_right_panel, "Lab").on_hover_text("Show/hide Leaf Lab & Macro Profile drawer");
            ui.toggle_value(&mut state.show_bottom_drawer, "Drawer").on_hover_text("Show/hide Edit Stack / Seed Carousel / USD drawer");
            ui.add_enabled_ui(!state.photo.files.is_empty(), |ui| ui.toggle_value(&mut state.photo.show, "Photo"))
                .response
                .on_hover_text("Reference photo beside the plant. Looked for in target/inputs/photos/<species>, or the folder given with --photos");
            if ui.small_button("?").on_hover_text("Keyboard shortcuts").clicked() {
                state.show_hotkeys = !state.show_hotkeys;
            }
            ui.separator();
            if ui
                .add_enabled(!state.undo_stack.is_empty(), egui::Button::new("Undo"))
                .on_hover_text(format!("Undo ({} steps) — Cmd/Ctrl+Z", state.undo_stack.len()))
                .clicked()
                && let Some(prev) = state.undo_stack.pop() {
                    let sp_changed = prev.id != state.recipe.id;
                    state.redo_stack.push(state.recipe.clone());
                    state.recipe = prev;
                    state.refresh_dirty();
                    state.sync_ui_from_recipe();
                    act.changed_hero = true;
                    if sp_changed { act.auto_frame = true; }
                }
            if ui
                .add_enabled(!state.redo_stack.is_empty(), egui::Button::new("Redo"))
                .on_hover_text(format!("Redo ({} steps) — Cmd/Ctrl+Shift+Z", state.redo_stack.len()))
                .clicked()
                && let Some(next) = state.redo_stack.pop() {
                    let sp_changed = next.id != state.recipe.id;
                    state.undo_stack.push(state.recipe.clone());
                    state.recipe = next;
                    state.refresh_dirty();
                    state.sync_ui_from_recipe();
                    act.changed_hero = true;
                    if sp_changed { act.auto_frame = true; }
                }
            let default_save = state.recipe_path.clone().unwrap_or_else(|| {
                let dir = std::env::var("SYLVA_RECIPE_DIR").unwrap_or_else(|_| "out".into());
                std::path::PathBuf::from(dir).join(format!("{}.toml", state.recipe.id))
            });
            let save_lbl = if state.dirty { "Save*" } else { "Save" };
            let save_btn = if state.dirty {
                egui::Button::new(RichText::new(save_lbl).color(Color32::from_rgb(250, 200, 92)).strong())
            } else {
                egui::Button::new(save_lbl)
            };
            if ui.add(save_btn).on_hover_text(format!("Save recipe -> {}", default_save.display())).clicked() {
                state.save();
            }
            if ui.button("Reload").on_hover_text("Reload active recipe from saved file or built-in preset").clicked() {
                let loaded = if let Some(ref rp) = state.recipe_path {
                    load_from_path_or_id(&rp.to_string_lossy())
                } else {
                    load_builtin(&state.recipe.id)
                };
                match loaded {
                    Ok(r) => {
                        state.push_undo();
                        state.recipe = r;
                        state.saved_recipe_toml = state.recipe.to_toml().unwrap_or_default();
                        state.sync_ui_from_recipe();
                        state.dirty = false;
                        act.changed_hero = true;
                        act.auto_frame = true;
                        state.status_msg = format!("Reloaded {}", state.recipe.id);
                    }
                    Err(e) => state.status_msg = format!("Reload failed: {e}"),
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tgt_lbl = match state.target {
                    TargetProfile::Nanite => "Std",
                    TargetProfile::Lod => "LOD",
                    TargetProfile::Ue57 => "UE5.7",
                };
                let res_lbl = if state.export_tex_res >= 1024 {
                    format!("{}K", state.export_tex_res / 1024)
                } else {
                    format!("{}px", state.export_tex_res)
                };
                let exp_lbl = if state.pending_export {
                    "Exporting...".to_string()
                } else {
                    format!("Export ({tgt_lbl} {res_lbl})")
                };
                if ui.add_enabled(!state.pending_export, egui::Button::new(RichText::new(exp_lbl).strong()).fill(Color32::from_rgb(46, 108, 66))).clicked() {
                    act.export_clicked = true;
                }
                if ui.button("Frame").on_hover_text("Frame camera on asset — hotkey F").clicked() {
                    state.frame_camera();
                }
                ui.checkbox(&mut state.show_mannequin, "Ref").on_hover_text("Toggle 1.8m scale mannequin (or 0.5m rod on small flora) — hotkey M").changed();
                ui.checkbox(&mut state.show_ground, "Grid").on_hover_text("Toggle ground plane & meter grid — hotkey G");
            });
        });
    });

    if state.show_hotkeys {
        egui::Window::new("Keyboard Shortcuts")
            .collapsible(false)
            .resizable(false)
            .open(&mut state.show_hotkeys)
            .show(&ctx, |ui| {
                egui::Grid::new("hotkeys_grid").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                    for (k, d) in [
                        ("R", "Randomize seed"),
                        ("F", "Frame camera on asset"),
                        ("G", "Toggle meter grid"),
                        ("M", "Toggle 1.8m scale mannequin"),
                        ("Space", "Cycle wind preset"),
                        ("1–4", "Switch season (Spr/Sum/Aut/Win)"),
                        ("Cmd/Ctrl+Z", "Undo recipe edit"),
                        ("Cmd/Ctrl+Shift+Z", "Redo recipe edit"),
                        ("Cmd/Ctrl+S", "Save recipe TOML"),
                        ("Cmd/Ctrl+E", "Export USD package"),
                    ] {
                        ui.label(RichText::new(k).strong().monospace());
                        ui.label(d);
                        ui.end_row();
                    }
                });
            });
    }

    // Bottom status strip
    egui::Panel::bottom("status").exact_size(25.0).show(root_ui, |ui| {
        ui.horizontal_centered(|ui| {
            if state.current_draft || state.pending_build {
                ui.label(RichText::new("[DRAFT]").small().strong().color(Color32::from_rgb(245, 186, 72)));
            }
            ui.label(RichText::new(&state.status_msg).small().color(Color32::from_rgb(176, 192, 184)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "Nanite: {}K tris stored, {} parts, {} placed | {} | Bones: {} | Gen: {:.1} ms",
                        fmt_commas(state.last_asset.nanite_cost().stored_triangles / 1000),
                        state.last_asset.nanite_cost().parts,
                        fmt_commas(state.last_asset.organs().len()),
                        state.last_asset.traditional_cost(true).map_or("LODs: not built".to_string(), |t| {
                            let k: Vec<String> = t.levels.iter().take(4).map(|l| format!("{:.1}", l.triangles as f32 / 1000.0)).collect();
                            format!("LODs: {}K tris + impostor", k.join(" / "))
                        }),
                        state.last_asset.graph.skeleton.len(),
                        state.last_asset.timings.total,
                    ))
                    .small()
                    .strong(),
                );
            });
        });
    });

    // Optional Bottom Drawer: Edit Stack | Seed Carousel | USD & usdchecker
    if state.show_bottom_drawer {
        egui::Panel::bottom("bottom_drawer").exact_size(140.0).show(root_ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.drawer_tab, DrawerTab::EditStack, "Edit Stack (Undo/Redo)");
                ui.selectable_value(&mut state.drawer_tab, DrawerTab::SeedCarousel, "Seed Carousel (6)");
                ui.selectable_value(&mut state.drawer_tab, DrawerTab::UsdExport, "USD & usdchecker");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!state.pending_export, egui::Button::new("Sync to usdview")).clicked() {
                        act.sync_usdview = true;
                    }
                });
            });
            ui.separator();
            match state.drawer_tab {
                DrawerTab::EditStack => {
                    ui.horizontal_wrapped(|ui| {
                        if !state.scissor_active && ui.button("+ Prune Plane").clicked() {
                            state.push_undo();
                            state.recipe.edits.push(EditOp::PrunePlane {
                                lineage: "0".into(),
                                t: state.scissor_cut_y,
                                plane_normal: [0.0, 1.0, 0.0],
                                spawn_regrowth: state.spawn_regrowth,
                                emit_debris: state.emit_debris,
                            });
                            act.changed_hero = true;
                        }
                        if ui.button("+ Topiary Box SDF").clicked() {
                            state.push_undo();
                            let h = state.last_asset.graph.height() * 0.5;
                            let r = (state.recipe.growth.crown_radius * 0.72).max(0.8);
                            state.recipe.edits.push(EditOp::ForceVolume {
                                kind: sylva_core::ForceVolumeKind::TopiarySdf,
                                center: [0.0, h, 0.0],
                                half_extents: [r, h * 0.7, r],
                            });
                            act.changed_hero = true;
                        }
                        if !state.recipe.edits.is_empty() && ui.button("Clear All").clicked() {
                            state.push_undo();
                            state.recipe.edits.clear();
                            act.changed_hero = true;
                        }
                        if state.scissor_active {
                            ui.separator();
                            let has_prune = state.recipe.edits.iter().any(|e| matches!(e, EditOp::PrunePlane { .. }));
                            let cut_m = state.scissor_cut_y_world();
                            ui.label(RichText::new(if has_prune { format!("Active Cut Y ({cut_m:.2}m):") } else { format!("Next Cut Y ({cut_m:.2}m):") }).small().color(Color32::from_rgb(245, 130, 110)));
                            let sr = ui.add(egui::Slider::new(&mut state.scissor_cut_y, 0.10..=0.94).fixed_decimals(2));
                            if has_prune && sr.dragged() && sr.changed() {
                                state.begin_drag_snapshot();
                                if let Some(EditOp::PrunePlane { t, .. }) = state.recipe.edits.iter_mut().rev().find(|e| matches!(e, EditOp::PrunePlane { .. })) {
                                    *t = state.scissor_cut_y;
                                }
                                act.changed_draft = true;
                            }
                            if has_prune && (sr.drag_stopped() || (sr.changed() && !sr.dragged())) {
                                if sr.changed() && !sr.dragged() && state.pre_drag_recipe.is_none() {
                                    state.push_undo();
                                }
                                if let Some(EditOp::PrunePlane { t, .. }) = state.recipe.edits.iter_mut().rev().find(|e| matches!(e, EditOp::PrunePlane { .. })) {
                                    *t = state.scissor_cut_y;
                                }
                                state.commit_drag_snapshot();
                                act.changed_hero = true;
                            }
                            if !has_prune {
                                ui.checkbox(&mut state.spawn_regrowth, "Regrowth");
                                let has_trees = matches!(state.recipe.solver, sylva_core::GrowthSolver::PalubickiSelfOrg | sylva_core::GrowthSolver::ConiferWhorled);
                                ui.add_enabled(has_trees, egui::Checkbox::new(&mut state.emit_debris, "Debris"))
                                    .on_disabled_hover_text("Branch debris is emitted for broadleaf/conifer trees");
                            }
                            if ui.button("+ Add Cut").clicked() {
                                state.push_undo();
                                state.recipe.edits.push(EditOp::PrunePlane {
                                    lineage: "0".into(),
                                    t: state.scissor_cut_y,
                                    plane_normal: [0.0, 1.0, 0.0],
                                    spawn_regrowth: state.spawn_regrowth,
                                    emit_debris: state.emit_debris,
                                });
                                act.changed_hero = true;
                            }
                        }
                    });
                    egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
                        if state.recipe.edits.is_empty() {
                            ui.label(RichText::new("No declarative [[edits]] active. Use Scissor tool or + buttons.").small().color(Color32::GRAY));
                        } else {
                            let mut rm_idx = None;
                            let mut nudge: Option<(usize, f32)> = None;
                            let mut toggle_reg: Option<usize> = None;
                            let mut toggle_deb: Option<usize> = None;
                            for (i, op) in state.recipe.edits.iter().enumerate() {
                                let label = match op {
                                    EditOp::PrunePlane { t, .. } => {
                                        let y_m = state.last_asset.graph.bounds_min.y + state.reference_height() * t;
                                        format!("#{:02}  Prune Plane  |  Cut t={:.2} ({:.2}m)", i + 1, t, y_m)
                                    }
                                    EditOp::ForceVolume { kind, half_extents, .. } => format!(
                                        "#{:02}  Force Volume ({})  |  Half: {:.1}x{:.1}x{:.1}m",
                                        i + 1, kind.as_str(), half_extents[0], half_extents[1], half_extents[2]
                                    ),
                                    EditOp::GuideSpline { target_role, strength, .. } => format!(
                                        "#{:02}  Guide Spline ({target_role})  |  Strength: {:.2}",
                                        i + 1, strength
                                    ),
                                };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(label).small().color(Color32::from_rgb(212, 228, 214)));
                                    if let EditOp::PrunePlane { spawn_regrowth, emit_debris, .. } = op {
                                        let has_trees = matches!(state.recipe.solver, sylva_core::GrowthSolver::PalubickiSelfOrg | sylva_core::GrowthSolver::ConiferWhorled);
                                        if ui.small_button("-").on_hover_text("Lower cut 0.04").clicked() {
                                            nudge = Some((i, -0.04));
                                        }
                                        if ui.small_button("+").on_hover_text("Raise cut 0.04").clicked() {
                                            nudge = Some((i, 0.04));
                                        }
                                        if ui.add_enabled(true, egui::Button::new(RichText::new(if *spawn_regrowth { "Regrowth:ON" } else { "Regrowth:OFF" }).small())).clicked() {
                                            toggle_reg = Some(i);
                                        }
                                        if ui.add_enabled(has_trees, egui::Button::new(RichText::new(if *emit_debris { "Debris:ON" } else { "Debris:OFF" }).small()))
                                            .on_disabled_hover_text("Branch debris is emitted for broadleaf/conifer trees")
                                            .clicked()
                                        {
                                            toggle_deb = Some(i);
                                        }
                                    }
                                    if ui.small_button("X").clicked() {
                                        rm_idx = Some(i);
                                    }
                                });
                            }
                            if let Some(ti) = toggle_reg {
                                state.push_undo();
                                if let Some(EditOp::PrunePlane { spawn_regrowth, .. }) = state.recipe.edits.get_mut(ti) {
                                    *spawn_regrowth = !*spawn_regrowth;
                                }
                                act.changed_hero = true;
                            }
                            if let Some(ti) = toggle_deb {
                                state.push_undo();
                                if let Some(EditOp::PrunePlane { emit_debris, .. }) = state.recipe.edits.get_mut(ti) {
                                    *emit_debris = !*emit_debris;
                                }
                                act.changed_hero = true;
                            }
                            if let Some((ni, delta)) = nudge {
                                state.push_undo();
                                if let Some(EditOp::PrunePlane { t, .. }) = state.recipe.edits.get_mut(ni) {
                                    *t = (*t + delta).clamp(0.10, 0.94);
                                    state.scissor_cut_y = *t;
                                }
                                act.changed_hero = true;
                            }
                            if let Some(ri) = rm_idx {
                                state.push_undo();
                                state.recipe.edits.remove(ri);
                                act.changed_hero = true;
                            }
                        }
                    });
                }
                DrawerTab::SeedCarousel => {
                    ui.horizontal(|ui| {
                        let lbl = if state.carousel_dirty {
                            "Updating variants..."
                        } else {
                            "Click a variant to use its seed. The little pictures show branches and leaf places only."
                        };
                        ui.label(RichText::new(lbl).small().color(if state.carousel_dirty { Color32::from_rgb(245, 186, 72) } else { Color32::GRAY }));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Reroll 6").clicked() {
                                for (k, seed) in state.carousel_seeds.iter_mut().enumerate() {
                                    *seed = sylva_core::splitmix64(seed.wrapping_add(7919 + k as u64 * 101)) % 99_999;
                                }
                                state.carousel_dirty = true;
                            }
                        });
                    });
                    ui.columns(6, |cols| {
                        for (i, col) in cols.iter_mut().enumerate() {
                            let sd = state.carousel_seeds[i];
                            let (inst, h) = state.carousel_stats[i];
                            let sel = state.seed == sd;
                            let w = col.available_width();
                            let (card_r, resp) = col.allocate_exact_size(EguiVec2::new(w, 74.0), egui::Sense::click());
                            let p = col.painter();
                            let bg = if sel { Color32::from_rgb(42, 62, 54) } else { Color32::from_rgb(32, 38, 44) };
                            let bd = if sel { Color32::from_rgb(122, 220, 138) } else { Color32::from_rgb(56, 66, 76) };
                            p.rect_filled(card_r, 5.0, bg);
                            p.rect_stroke(card_r, 5.0, Stroke::new(if sel { 1.8 } else { 1.0 }, bd), egui::StrokeKind::Inside);
                            // Responsive projected PlantGraph silhouette thumbnail (never clips below 1150px!)
                            let thumb_w = (card_r.width() * 0.44).clamp(52.0, 76.0);
                            let thumb_r = Rect::from_min_size(Pos2::new(card_r.left() + 6.0, card_r.top() + 6.0), EguiVec2::new(thumb_w, 62.0));
                            let txt_x = thumb_r.right() + 6.0;
                            p.rect_filled(thumb_r, 3.0, Color32::from_rgb(22, 27, 32));
                            if let Some(th) = state.carousel_thumbs.get(i) {
                                for &(a, b, sw) in &th.segs {
                                    let pa = Pos2::new(thumb_r.left() + a[0] * thumb_r.width(), thumb_r.top() + a[1] * thumb_r.height());
                                    let pb = Pos2::new(thumb_r.left() + b[0] * thumb_r.width(), thumb_r.top() + b[1] * thumb_r.height());
                                    p.line_segment([pa, pb], Stroke::new(sw, Color32::from_rgb(128, 98, 70)));
                                }
                                let fc = state.recipe.foliage.color_for_season(state.season);
                                let to_srgb = |c: f32| -> u8 {
                                    let x = c.clamp(0.0, 1.0);
                                    let s = if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
                                    (s.clamp(0.0, 1.0) * 255.0).round() as u8
                                };
                                let dot_col = Color32::from_rgba_unmultiplied(
                                    to_srgb(fc.x * 1.35).max(56),
                                    to_srgb(fc.y * 1.35).max(76),
                                    to_srgb(fc.z * 1.35).max(46),
                                    230,
                                );
                                for &dt in &th.dots {
                                    let pd = Pos2::new(thumb_r.left() + dt[0] * thumb_r.width(), thumb_r.top() + dt[1] * thumb_r.height());
                                    p.circle_filled(pd, 1.9, dot_col);
                                }
                            }
                            p.text(Pos2::new(txt_x, card_r.top() + 12.0), egui::Align2::LEFT_TOP, format!("Seed {sd}"), egui::FontId::proportional(11.5), Color32::from_rgb(232, 240, 234));
                            p.text(Pos2::new(txt_x, card_r.top() + 31.0), egui::Align2::LEFT_TOP, if inst > 0 || h > 0.0 { format!("{inst} inst") } else { "not grown yet".into() }, egui::FontId::proportional(10.5), Color32::from_rgb(172, 192, 180));
                            p.text(Pos2::new(txt_x, card_r.top() + 48.0), egui::Align2::LEFT_TOP, if h > 0.0 { format!("H={h:.1}m") } else { String::new() }, egui::FontId::proportional(10.5), Color32::from_rgb(152, 176, 164));
                            if resp.clicked() && state.seed != sd {
                                state.push_undo();
                                state.seed = sd;
                                state.recipe.default_seed = sd;
                                state.refresh_dirty();
                                act.changed_hero = true;
                            }
                        }
                    });
                }
                DrawerTab::UsdExport => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Target:");
                        let prev_t = state.target;
                        ui.selectable_value(&mut state.target, TargetProfile::Nanite, "Standard").on_hover_text("The full plant first; detail levels as a variant");
                        ui.selectable_value(&mut state.target, TargetProfile::Lod, "LOD").on_hover_text("LOD0–LOD3 fallback cards + hemi-octahedral impostor");
                        ui.selectable_value(&mut state.target, TargetProfile::Ue57, "UE5.7").on_hover_text("Adds UE5.7 NaniteAssembly*API & unreal:* metadata");
                        if state.target != prev_t {
                            state.push_undo();
                            state.recipe.target = state.target;
                            state.refresh_dirty();
                            state.usdchecker_log = "Target changed — re-export & run usdchecker".to_string();
                        }
                        ui.separator();
                        ui.label("Tex Res:");
                        let prev_res = state.export_tex_res;
                        for &res in &[512u32, 1024, 2048, 4096, 8192] {
                            let lbl = if res >= 1024 { format!("{}K", res / 1024) } else { format!("{res}px") };
                            ui.selectable_value(&mut state.export_tex_res, res, lbl);
                        }
                        if state.export_tex_res != prev_res {
                            let exp_lbl = if state.export_tex_res >= 1024 {
                                format!("{}K", state.export_tex_res / 1024)
                            } else {
                                format!("{}px", state.export_tex_res)
                            };
                            state.status_msg = format!("Ready (Preview: 512px | Export: {exp_lbl})");
                        }
                        ui.checkbox(&mut state.write_usdz, ".usdz").on_hover_text("Bundle self-contained .usdz archive alongside .usda");
                        ui.checkbox(&mut state.include_impostor, "Impostor").on_hover_text("Bake 8×8 hemi-octahedral impostor atlas & normal map");
                        if ui.add_enabled(!state.pending_export, egui::Button::new("Export Now")).clicked() {
                            act.export_clicked = true;
                        }
                        let chk_running = state.usdchecker_log.starts_with("Running");
                        if ui.add_enabled(!chk_running, egui::Button::new(if chk_running { "Checking..." } else { "Run usdchecker" }).small()).clicked() {
                            act.run_usdchecker = true;
                        }
                        ui.label("Out:")
                            .on_hover_text("Parent export directory. Asset exports to <Out>/<species_id>/ and .usdview_reload is written to <Out>/.");
                        ui.add(egui::TextEdit::singleline(&mut state.export_dir).desired_width(124.0))
                            .on_hover_text("Parent export directory (e.g. 'out' -> out/<species_id>/ + out/.usdview_reload)");
                        let leaf_res = state.export_tex_res.min(2048);
                        ui.label(RichText::new(format!("-> {}/{}/ ({}px bark / {}px leaf)", state.export_dir.trim_end_matches('/'), state.recipe.id, state.export_tex_res, leaf_res)).small().color(Color32::from_rgb(184, 200, 192)));
                    });
                    let chk_col = if state.usdchecker_log.starts_with("PASS") {
                        Color32::from_rgb(112, 214, 122)
                    } else if state.usdchecker_log.contains("not found") {
                        Color32::from_rgb(235, 185, 80)
                    } else if state.usdchecker_log.starts_with("FAIL") || state.usdchecker_log.starts_with("ERR") {
                        Color32::from_rgb(245, 96, 86)
                    } else {
                        Color32::from_rgb(172, 180, 176)
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("usdchecker_log_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                        .max_height(68.0)
                        .show(ui, |ui| {
                        let has_log = !state.usdchecker_log.trim().is_empty() && state.usdchecker_log != "Not run yet";
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("usdchecker: {}", state.usdchecker_log)).small().color(chk_col));
                            if ui
                                .add_enabled(has_log, egui::Button::new("Copy Log").small())
                                .on_disabled_hover_text("Run usdchecker first to capture output")
                                .clicked()
                            {
                                ui.ctx().copy_text(state.usdchecker_log.clone());
                            }
                        });
                    });
                }
            }
        });
    }

    // Left Panel: Quick Mode OR SpeedTree-style Graph DAG Mode (always-visible scrollbar!)
    egui::Panel::left("left_panel").default_size(278.0).resizable(true).show(root_ui, |ui| {
        let lp_w = ui.available_width();
        ui.spacing_mut().slider_width = (lp_w * 0.44).clamp(112.0, 155.0);
        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
            if state.ui_mode == UiMode::Graph {
                draw_graph_dag_panel(ui, state, &mut act);
                return;
            }
            if state.ui_mode == UiMode::Fields {
                draw_fields_panel(ui, state, &mut act);
                return;
            }
            ui.add_space(2.0);
            ui.heading(RichText::new("Quick Mode").size(15.0));
            ui.label(RichText::new(format!("{} built-in species", state.species_ids.len())).small().color(Color32::GRAY));
            ui.separator();

            ui.label("Species Preset");
            let short_species = state
                .recipe
                .display_name
                .split(" (")
                .next()
                .unwrap_or(&state.recipe.display_name)
                .to_string();
            let sp_resp = egui::ComboBox::from_id_salt("species_dd")
                .selected_text(short_species)
                .width((ui.available_width() - 8.0).max(160.0))
                .show_ui(ui, |ui| {
                    let mut last_fam = String::new();
                    let mut picked: Option<(usize, &'static str)> = None;
                    for (i, &id) in state.species_ids.iter().enumerate() {
                        let (fam, name) = &state.species_labels[i];
                        if fam != &last_fam {
                            if !last_fam.is_empty() {
                                ui.separator();
                            }
                            ui.label(RichText::new(fam.to_uppercase()).small().strong().color(Color32::from_rgb(132, 186, 128)));
                            last_fam = fam.clone();
                        }
                        if ui.selectable_value(&mut state.species_idx, i, name).clicked() {
                            picked = Some((i, id));
                        }
                    }
                    if let Some((i, id)) = picked
                        && let Ok(r) = load_builtin(id) {
                            state.push_undo();
                            state.species_idx = i;
                            state.recipe = r;
                            state.saved_recipe_toml = state.recipe.to_toml().unwrap_or_default();
                            state.recipe_path = None;
                            state.include_impostor = sylva_core::impostor_recommended(&state.recipe, state.recipe.growth.height);
                            state.dirty = false;
                            state.sync_ui_from_recipe();
                            act.changed_hero = true;
                            act.auto_frame = true;
                        }
                });
            sp_resp.response.on_hover_text(&state.recipe.display_name);

            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label("Seed");
                let sr = ui.add(egui::DragValue::new(&mut state.seed).speed(1.0));
                if sr.dragged() && sr.changed() {
                    state.begin_drag_snapshot();
                    state.recipe.default_seed = state.seed;
                    act.changed_draft = true;
                }
                if sr.drag_stopped() || (sr.changed() && !sr.dragged()) {
                    if sr.changed() && !sr.dragged() && state.pre_drag_recipe.is_none() {
                        state.push_undo();
                    }
                    state.recipe.default_seed = state.seed;
                    state.commit_drag_snapshot();
                    state.mark_carousel_dirty();
                    act.changed_hero = true;
                }
            if ui.button("Random (R)").clicked() {
                state.push_undo();
                state.seed = sylva_core::splitmix64(state.seed.wrapping_add(1337)) % 99_999;
                state.recipe.default_seed = state.seed;
                state.mark_carousel_dirty();
                act.changed_hero = true;
            }
            });

            ui.add_space(2.0);
            egui::Grid::new("macro_sliders").num_columns(2).spacing([8.0, 3.0]).show(ui, |ui| {
                ui.label("Age");
                let ar = ui.add(slider(&mut state.age, sylva_core::AGE_MIN..=sylva_core::AGE_MAX).fixed_decimals(2));
                if ar.dragged() && ar.changed() {
                    state.begin_drag_snapshot();
                    state.recipe.age = state.age;
                    act.changed_draft = true;
                }
                if ar.drag_stopped() || (ar.changed() && !ar.dragged()) {
                    if ar.changed() && !ar.dragged() && state.pre_drag_recipe.is_none() {
                        state.push_undo();
                    }
                    state.recipe.age = state.age;
                    state.commit_drag_snapshot();
                    state.mark_carousel_dirty();
                    act.changed_hero = true;
                }
                ui.end_row();
                ui.label("Density");
                let dr = ui.add(slider(&mut state.canopy_density, sylva_core::CANOPY_DENSITY_MIN..=sylva_core::CANOPY_DENSITY_MAX).fixed_decimals(2));
                if dr.dragged() && dr.changed() {
                    state.begin_drag_snapshot();
                    state.recipe.foliage.canopy_density = state.canopy_density;
                    act.changed_draft = true;
                }
                if dr.drag_stopped() || (dr.changed() && !dr.dragged()) {
                    if dr.changed() && !dr.dragged() && state.pre_drag_recipe.is_none() {
                        state.push_undo();
                    }
                    state.recipe.foliage.canopy_density = state.canopy_density;
                    state.commit_drag_snapshot();
                    state.mark_carousel_dirty();
                    act.changed_hero = true;
                }
                ui.end_row();
            });

            // Collapsible Shape & Materials editor (height, crown, bark style, colors, moss)
            ui.add_space(2.0);
            egui::CollapsingHeader::new(RichText::new("Shape & Materials").size(12.5)).default_open(false).show(ui, |ui| {
                let lin_to_srgb = |c: f32| -> u8 {
                    let x = c.clamp(0.0, 1.0);
                    let s = if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
                    (s.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                let srgb_to_lin = |b: u8| -> f32 {
                    let x = b as f32 / 255.0;
                    if x <= 0.040_45 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
                };
                let before_shape = state.recipe.clone();
                egui::Grid::new("shape_mat_grid").num_columns(2).spacing([8.0, 2.5]).show(ui, |ui| {
                    let record_shape = |st: &mut StudioState, resp: &egui::Response, before: &SpeciesRecipe, act: &mut UiActions| {
                        if resp.dragged() && resp.changed() {
                            if st.pre_drag_recipe.is_none() {
                                st.pre_drag_recipe = Some(before.clone());
                            }
                            act.changed_draft = true;
                        }
                        if resp.drag_stopped() {
                            st.commit_drag_snapshot();
                            st.refresh_dirty();
                            st.mark_carousel_dirty();
                            act.changed_hero = true;
                        } else if resp.changed() && !resp.dragged() {
                            st.undo_stack.push(before.clone());
                            if st.undo_stack.len() > 40 { st.undo_stack.remove(0); }
                            st.redo_stack.clear();
                            st.refresh_dirty();
                            st.mark_carousel_dirty();
                            act.changed_hero = true;
                        }
                    };
                    ui.label("Height (m)").on_hover_text("Target scaffold height (realized apex height can overshoot ~15–45% with crown limbs).");
                    let hr = ui.add(slider(&mut state.recipe.growth.height, 0.15..=32.0).fixed_decimals(2));
                    record_shape(state, &hr, &before_shape, &mut act);
                    ui.end_row();
                    ui.label("Crown Rad (m)");
                    let cr = ui.add(slider(&mut state.recipe.growth.crown_radius, 0.12..=14.0).fixed_decimals(2));
                    record_shape(state, &cr, &before_shape, &mut act);
                    ui.end_row();
                    ui.label("Crown Base");
                    let cbr = ui.add(slider(&mut state.recipe.growth.crown_base, 0.0..=0.92).fixed_decimals(2));
                    record_shape(state, &cbr, &before_shape, &mut act);
                    ui.end_row();
                    ui.label("Bark Style");
                    let prev_bs = state.recipe.bark.style;
                    let mut picked_bs = prev_bs;
                    egui::ComboBox::from_id_salt("bark_style_cb")
                        .width(125.0)
                        .selected_text(human_bark_style(prev_bs))
                        .show_ui(ui, |ui| {
                            use sylva_core::BarkStyle as BS;
                            for bs in [BS::FurrowedOak, BS::BirchLenticel, BS::WillowRidged, BS::ScotsPinePlated, BS::SpruceScaly, BS::PalmRinged, BS::SmoothGrey, BS::WeatheredGrey, BS::GreenCulm, BS::FibrousFern, BS::CypressFibrous, BS::Ridged] {
                                ui.selectable_value(&mut picked_bs, bs, human_bark_style(bs));
                            }
                        });
                    if picked_bs != prev_bs {
                        state.undo_stack.push(before_shape.clone());
                        if state.undo_stack.len() > 40 { state.undo_stack.remove(0); }
                        state.redo_stack.clear();
                        state.recipe.bark.style = picked_bs;
                        state.refresh_dirty();
                        state.mark_carousel_dirty();
                        act.changed_hero = true;
                    }
                    ui.end_row();
                    ui.label("Bark Base");
                    let mut bc = [lin_to_srgb(state.recipe.bark.base_color[0]), lin_to_srgb(state.recipe.bark.base_color[1]), lin_to_srgb(state.recipe.bark.base_color[2])];
                    let bc_resp = ui.color_edit_button_srgb(&mut bc);
                    if bc_resp.changed() {
                        if state.pre_drag_recipe.is_none() {
                            state.pre_drag_recipe = Some(before_shape.clone());
                        }
                        state.recipe.bark.base_color = [srgb_to_lin(bc[0]), srgb_to_lin(bc[1]), srgb_to_lin(bc[2])];
                        state.refresh_dirty();
                        state.mark_carousel_dirty();
                        act.changed_draft = true;
                    }
                    if bc_resp.lost_focus() && state.pre_drag_recipe.is_some() {
                        state.commit_drag_snapshot();
                        act.changed_hero = true;
                    }
                    ui.end_row();
                    ui.label("Leaf Color");
                    let mut fc = [lin_to_srgb(state.recipe.foliage.summer_color[0]), lin_to_srgb(state.recipe.foliage.summer_color[1]), lin_to_srgb(state.recipe.foliage.summer_color[2])];
                    let fc_resp = ui.color_edit_button_srgb(&mut fc);
                    if fc_resp.changed() {
                        if state.pre_drag_recipe.is_none() {
                            state.pre_drag_recipe = Some(before_shape.clone());
                        }
                        state.recipe.foliage.summer_color = [srgb_to_lin(fc[0]), srgb_to_lin(fc[1]), srgb_to_lin(fc[2])];
                        state.refresh_dirty();
                        state.mark_carousel_dirty();
                        act.changed_draft = true;
                    }
                    if fc_resp.lost_focus() && state.pre_drag_recipe.is_some() {
                        state.commit_drag_snapshot();
                        act.changed_hero = true;
                    }
                    ui.end_row();
                    ui.label("Base Moss");
                    let mr = ui.add(slider(&mut state.recipe.bark.base_moss, 0.0..=1.0).fixed_decimals(2));
                    record_shape(state, &mr, &before_shape, &mut act);
                    ui.end_row();
                });
            });

            ui.add_space(3.0);
            ui.label("Season (1-4)");
            ui.columns(4, |cols| {
                for (ci, &s) in Season::ALL.iter().enumerate() {
                    let lbl = match s {
                        Season::Spring => "Spr",
                        Season::Summer => "Sum",
                        Season::Autumn => "Aut",
                        Season::Winter => "Win",
                    };
                    if cols[ci].selectable_value(&mut state.season, s, lbl).clicked() && state.recipe.season != s {
                        state.push_undo();
                        state.recipe.season = s;
                        state.refresh_dirty();
                        state.mark_carousel_dirty();
                        act.changed_hero = true;
                    }
                }
            });

            ui.add_space(3.0);
            ui.label("Style Profile");
            egui::ComboBox::from_id_salt("style_dd")
                .selected_text(human_style_name(state.style))
                .width((ui.available_width() - 8.0).max(160.0))
                .show_ui(ui, |ui| {
                    for st in [
                        StyleProfile::NaniteRealistic,
                        StyleProfile::RealtimeCards,
                        StyleProfile::StylizedPainterly,
                        StyleProfile::Toon,
                        StyleProfile::LowPoly,
                        StyleProfile::Voxel,
                    ] {
                        if ui.selectable_value(&mut state.style, st, human_style_name(st)).clicked() && state.recipe.style != st {
                            state.push_undo();
                            state.recipe.style = st;
                            state.refresh_dirty();
                            act.changed_hero = true;
                        }
                    }
                });

            ui.add_space(4.0);
            ui.separator();
            ui.heading(RichText::new("Lighting & Wind").size(13.0));
            egui::Grid::new("light_sliders").num_columns(2).spacing([8.0, 2.5]).show(ui, |ui| {
                ui.label("Sun Az");
                ui.add(egui::Slider::new(&mut state.sun_azimuth, 0.0..=360.0).fixed_decimals(0).suffix(" deg"));
                ui.end_row();
                ui.label("Sun El");
                ui.add(egui::Slider::new(&mut state.sun_elevation, 10.0..=85.0).fixed_decimals(0).suffix(" deg"));
                ui.end_row();
            });
            ui.columns(4, |cols| {
                for (ci, wp) in [WindPreset::Calm, WindPreset::Breeze, WindPreset::Gust, WindPreset::Storm].iter().enumerate() {
                    cols[ci].selectable_value(&mut state.wind_preset, *wp, wp.label());
                }
            });

            draw_level_row(ui, state);

            ui.add_space(4.0);
            ui.separator();
            ui.heading(RichText::new("Measured").size(13.0));
            let ok_col = Color32::from_rgb(112, 214, 122);
            let warn_col = Color32::from_rgb(235, 185, 80);
            let reuse = state.last_asset.effective_triangles() as f32
                / state.last_asset.unique_triangles().max(1) as f32;
            let skel_m = &state.last_asset.skeleton_mesh;
            let mesh_ok = |m: &sylva_core::MeshData| {
                m.normals.len() == m.positions.len()
                    && m.uvs.len() == m.positions.len()
                    && m.normals.iter().all(|n| n.is_finite() && n.length_squared() > 1e-6)
                    && m.uvs.iter().all(|u| u.is_finite())
            };
            let skel_ok = mesh_ok(skel_m)
                && state.last_asset.prototypes.iter().all(|p| mesh_ok(&p.wood) && mesh_ok(&p.foliage) && mesh_ok(&p.accent));
            let total_verts = skel_m.vertex_count()
                + state.last_asset.prototypes.iter().map(|p| p.wood.vertex_count() + p.foliage.vertex_count() + p.accent.vertex_count()).sum::<usize>();
            let proto_cnt = state.last_asset.prototypes.len();
            let bone_cnt = state.last_asset.graph.skeleton.len();
            let inst_cnt = state.last_asset.organs().len();
            let inst_reuse = if proto_cnt > 0 { inst_cnt as f32 / proto_cnt as f32 } else { 0.0 };
            let proto_msg = if inst_cnt == 0 {
                format!("Prototypes: {proto_cnt} (0 inst)")
            } else {
                format!("Prototypes: {proto_cnt} (avg {inst_reuse:.0}/proto | {reuse:.0}x reuse | {inst_cnt} inst)")
            };
            let wood_u_k = (state.last_asset.skeleton_mesh.triangle_count() as f32 / 1e3).round() as usize;
            let cost = state.last_asset.nanite_cost();
            let fol_u_k = (cost.stored_triangles - cost.trunk_triangles) / 1000;
            let uniq_eff_msg = format!(
                "Stored: {}K tris trunk + {}K parts",
                fmt_commas(wood_u_k),
                fmt_commas(fol_u_k),
            );
            let info_col = Color32::from_rgb(122, 168, 214);
            let checks: [(Option<bool>, String); 5] = [
                (None, shown_msg(state)),
                (
                    Some(skel_ok),
                    if skel_ok {
                        format!("Normals and UVs finite on all {} vertices", fmt_commas(total_verts))
                    } else {
                        "Some normals or UVs are missing or not finite".to_string()
                    },
                ),
                (None, proto_msg),
                (None, uniq_eff_msg),
                (None, format!("Bones: {bone_cnt}")),
            ];
            for (ok_opt, msg) in checks {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(EguiVec2::new(10.0, 10.0), egui::Sense::hover());
                    let dot_c = match ok_opt {
                        Some(true) => ok_col,
                        Some(false) => warn_col,
                        None => info_col,
                    };
                    ui.painter().circle_filled(rect.center(), 3.6, dot_c);
                    ui.label(RichText::new(msg).color(Color32::from_rgb(198, 224, 198)).size(11.5));
                });
            }

            ui.add_space(4.0);
            ui.separator();
            let t = &state.last_asset.timings;
            ui.label(RichText::new("Timings (ms)").size(12.5).strong());
            ui.label(
                RichText::new(format!("Grow {:.1}  |  Bark {:.1}  |  Proto {:.1}", t.growth, t.bark_mesh, t.prototypes))
                    .small()
                    .color(Color32::from_rgb(186, 200, 194)),
            );
            ui.label(
                RichText::new(format!("Tex {:.1}  |  Total: {:.1}", t.textures, t.total))
                    .small()
                    .strong()
                    .color(Color32::from_rgb(186, 200, 194)),
            );
        });
    });

    // Optional Right Panel: Spline Curve Editors + Leaf / Prototype Lab mini-viewport
    if state.show_right_panel {
        egui::Panel::right("right_inspector").default_size(295.0).resizable(true).show(root_ui, |ui| {
            egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                let panel_w = ui.available_width().max(180.0);
                // Shared aspect helper guarantees 1:1 Leaf Lab render target (zero squash!)
                let lab_h = lab_viewport_height(panel_w, state.show_bottom_drawer);
                state.last_lab_size = EguiVec2::new(panel_w, lab_h);
                ui.add_space(4.0);
                ui.heading(RichText::new("Leaf / Prototype Lab").size(14.0));
                if let Some(lab_id) = lab_tex_id {
                    let img = egui::load::SizedTexture::new(lab_id, EguiVec2::new(panel_w, lab_h));
                    let resp = ui.add(egui::Image::new(img).sense(egui::Sense::drag()));
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        state.lab_yaw -= d.x * 0.012;
                        state.lab_pitch = (state.lab_pitch + d.y * 0.010).clamp(-0.6, 1.35);
                    }
                    let lscroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if lscroll.abs() > 0.1 && resp.hovered() {
                        state.lab_zoom = (state.lab_zoom * (1.0 - lscroll * 0.0025)).clamp(0.35, 2.5);
                        ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
                    }
                    ui.painter().rect_stroke(resp.rect, 2.0, Stroke::new(1.0, Color32::from_rgb(56, 70, 62)), egui::StrokeKind::Inside);
                    // Exact scale bar projected from the active Leaf Lab camera (`lab_cam_dist`, `lab_cam_fov_deg`)!
                    let half_h_world = state.lab_cam_dist.max(0.05) * (state.lab_cam_fov_deg.to_radians() * 0.5).tan();
                    let px_per_m = (resp.rect.height() * 0.5) / half_h_world.max(1e-3);
                    let (bar_m, bar_lbl) = if 0.02 * px_per_m >= 28.0 {
                        (0.02f32, "2 cm")
                    } else if 0.05 * px_per_m >= 28.0 {
                        (0.05f32, "5 cm")
                    } else if 0.10 * px_per_m >= 26.0 {
                        (0.10f32, "10 cm")
                    } else if 0.25 * px_per_m >= 26.0 {
                        (0.25f32, "25 cm")
                    } else if 0.50 * px_per_m >= 24.0 {
                        (0.50f32, "50 cm")
                    } else {
                        (1.00f32, "1 m")
                    };
                    let bar_w = (bar_m * px_per_m).min((resp.rect.width() * 0.65).max(24.0));
                    let b0 = Pos2::new(resp.rect.left() + 10.0, resp.rect.bottom() - 12.0);
                    let b1 = Pos2::new(b0.x + bar_w, b0.y);
                    ui.painter().line_segment([b0, b1], Stroke::new(2.0, Color32::from_rgb(218, 232, 220)));
                    ui.painter().line_segment([b0 - EguiVec2::new(0.0, 4.0), b0 + EguiVec2::new(0.0, 3.0)], Stroke::new(1.5, Color32::from_rgb(218, 232, 220)));
                    ui.painter().line_segment([b1 - EguiVec2::new(0.0, 4.0), b1 + EguiVec2::new(0.0, 3.0)], Stroke::new(1.5, Color32::from_rgb(218, 232, 220)));
                    ui.painter().text(Pos2::new(b1.x + 6.0, b0.y - 6.0), egui::Align2::LEFT_TOP, bar_lbl, egui::FontId::proportional(9.5), Color32::from_rgb(218, 232, 220));
                }
                let pcnt = state.last_asset.prototypes.len();
                if pcnt > 0 {
                    state.proto_lab_idx = state.proto_lab_idx.min(pcnt - 1);
                    let cur_one = state.proto_lab_idx + 1;
                    ui.horizontal(|ui| {
                        if ui.small_button("<").clicked() {
                            state.proto_lab_idx = (state.proto_lab_idx + pcnt - 1) % pcnt;
                        }
                        let mut one_based = cur_one;
                        if ui
                            .add(
                                egui::Slider::new(&mut one_based, 1..=pcnt)
                                    .show_value(false)
                                    .text(format!("Proto {cur_one}/{pcnt}")),
                            )
                            .changed()
                        {
                            state.proto_lab_idx = one_based - 1;
                        }
                        if ui.small_button(">").clicked() {
                            state.proto_lab_idx = (state.proto_lab_idx + 1) % pcnt;
                        }
                        if ui.small_button("Reset Cam").clicked() {
                            state.lab_yaw = 0.71;
                            state.lab_pitch = 0.36;
                            state.lab_zoom = 1.0;
                        }
                    });
                }
                let shape_active = state.recipe.is_tree() || matches!(state.recipe.solver, sylva_core::GrowthSolver::Shrub | sylva_core::GrowthSolver::Vine);
                let shape_row = ui.add_enabled_ui(shape_active, |ui| {
                ui.spacing_mut().slider_width = (panel_w * 0.44).clamp(112.0, 155.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Shape:").small().color(Color32::GRAY));
                    let all_shapes = [
                        LeafShape::OakLobed,
                        LeafShape::BirchSerrate,
                        LeafShape::WillowLanceolate,
                        LeafShape::PineNeedleFascicle,
                        LeafShape::SpruceNeedleSpray,
                        LeafShape::MaplePalmate,
                        LeafShape::OliveNarrow,
                        LeafShape::CypressScale,
                        LeafShape::IvyLobed,
                        LeafShape::RhododendronOblong,
                        LeafShape::BuxusOval,
                    ];
                    egui::ComboBox::from_id_salt("leaf_shape_dd")
                        .selected_text(human_leaf_shape(state.recipe.foliage.leaf_shape))
                        .width((panel_w - 52.0).max(110.0))
                        .show_ui(ui, |ui| {
                            let cur_shape = state.recipe.foliage.leaf_shape;
                            for ls in all_shapes {
                                let mut tmp = cur_shape;
                                if ui.selectable_value(&mut tmp, ls, human_leaf_shape(ls)).clicked() && tmp != cur_shape {
                                    state.push_undo();
                                    state.recipe.foliage.leaf_shape = tmp;
                                    state.mark_carousel_dirty();
                                    act.changed_hero = true;
                                }
                            }
                        });
                });
                });
                if !shape_active {
                    shape_row.response.on_disabled_hover_text("Leaf blade shapes apply to branching tree, shrub, and vine solvers only.");
                }
                if shape_active {
                    ui.spacing_mut().slider_width = (panel_w * 0.44).clamp(112.0, 155.0);
                    let before_lab = state.recipe.clone();
                    let prev_ll = state.recipe.foliage.leaf_length;
                    let r_tl = ui.add(slider(&mut state.recipe.foliage.twig_length, 0.35..=2.2).text("Twig Len (m)"));
                    let r_lp = ui.add(slider(&mut state.recipe.foliage.leaves_per_prototype, 12..=240).text("Leaves/Proto"));
                    let prev_lw = state.recipe.foliage.leaf_width;
                    let r_ll = ui.add(slider(&mut state.recipe.foliage.leaf_length, sylva_core::LEAF_LEN_MIN..=sylva_core::LEAF_LEN_MAX).text("Leaf Len (m)"));
                    if r_ll.changed() && state.lock_leaf_aspect && prev_ll > 1e-4 {
                        let ratio = state.recipe.foliage.leaf_length / prev_ll;
                        state.recipe.foliage.leaf_width = (state.recipe.foliage.leaf_width * ratio)
                            .clamp(sylva_core::LEAF_WIDTH_MIN, sylva_core::LEAF_WIDTH_MAX);
                    }
                    let r_lw = ui.add(slider(&mut state.recipe.foliage.leaf_width, sylva_core::LEAF_WIDTH_MIN..=sylva_core::LEAF_WIDTH_MAX).text("Leaf Width (m)"));
                    if r_lw.changed() && state.lock_leaf_aspect && prev_lw > 1e-4 {
                        let ratio = state.recipe.foliage.leaf_width / prev_lw;
                        state.recipe.foliage.leaf_length = (state.recipe.foliage.leaf_length * ratio)
                            .clamp(sylva_core::LEAF_LEN_MIN, sylva_core::LEAF_LEN_MAX);
                    }
                    ui.checkbox(&mut state.lock_leaf_aspect, "Lock Aspect")
                        .on_hover_text("When enabled, scaling Leaf Len updates Leaf Width proportionally.");
                    let any_drag = (r_tl.dragged() && r_tl.changed())
                        || (r_lp.dragged() && r_lp.changed())
                        || (r_ll.dragged() && r_ll.changed())
                        || (r_lw.dragged() && r_lw.changed());
                    let any_stop = r_tl.drag_stopped() || r_lp.drag_stopped() || r_ll.drag_stopped() || r_lw.drag_stopped();
                    let any_chg = r_tl.changed() || r_lp.changed() || r_ll.changed() || r_lw.changed();
                    let any_drg = r_tl.dragged() || r_lp.dragged() || r_ll.dragged() || r_lw.dragged();
                    if any_drag {
                        if state.pre_drag_recipe.is_none() { state.pre_drag_recipe = Some(before_lab.clone()); }
                        act.changed_draft = true;
                    }
                    if any_stop {
                        state.commit_drag_snapshot();
                        state.mark_carousel_dirty();
                        act.changed_hero = true;
                    } else if any_chg && !any_drg {
                        state.undo_stack.push(before_lab);
                        if state.undo_stack.len() > 40 { state.undo_stack.remove(0); }
                        state.redo_stack.clear();
                        state.dirty = true;
                        act.changed_hero = true;
                    }
                }
                let proto_used = state
                    .last_asset
                    .organs()
                    .proto_id
                    .iter()
                    .filter(|p| p.0 as usize == state.proto_lab_idx)
                    .count();
                let (proto_tris, pw_tris, pf_tris, pa_tris) = state
                    .last_asset
                    .prototypes
                    .get(state.proto_lab_idx)
                    .map(|p| {
                        let w = p.wood.indices.len() / 3;
                        let f = p.foliage.indices.len() / 3;
                        let a = p.accent.indices.len() / 3;
                        (w + f + a, w, f, a)
                    })
                    .unwrap_or((0, 0, 0, 0));
                ui.label(
                    RichText::new(format!("Stats: {} tris (Wood:{} Fol:{} Acc:{}) | {} inst", fmt_commas(proto_tris), fmt_commas(pw_tris), fmt_commas(pf_tris), fmt_commas(pa_tris), fmt_commas(proto_used)))
                        .small()
                        .color(Color32::from_rgb(158, 198, 168)),
                );
                ui.label(
                    RichText::new(format!("Tex export: {}px bark / {}px leaf", state.export_tex_res, state.export_tex_res.min(2048)))
                        .small()
                        .color(Color32::from_rgb(186, 198, 192)),
                );

                ui.add_space(8.0);
                ui.separator();
                ui.heading(RichText::new("Macro Profile (Base->Tip)").size(13.0))
                    .on_hover_text("Interactive profile curves — drag vertically to adjust scalar shape parameter.");
                let mut curve_done = false;
                let before_curve = state.recipe.clone();
                let pipe_val = state.recipe.growth.pipe_exponent;
                // Natural upward-drag = thicker/higher curve (inverse of pipe_exponent so curve & mouse move together!)
                let pipe_vis_norm = 1.0 - ((pipe_val - 2.0) / 0.6).clamp(0.0, 1.0);
                let (d1, done1) = draw_curve_widget(
                    ui,
                    panel_w,
                    "Radius Taper (Pipe Model)",
                    &format!("{pipe_val:.2}  (2.0–2.6)"),
                    0.35,
                    pipe_vis_norm,
                    |t| (1.0 - t * 0.85).powf(pipe_val * 0.45),
                );
                if let Some(v) = d1 {
                    if state.pre_drag_recipe.is_none() { state.pre_drag_recipe = Some(before_curve.clone()); }
                    state.recipe.growth.pipe_exponent = (2.6 - v * 0.6).clamp(2.0, 2.6);
                    act.changed_draft = true;
                }
                curve_done |= done1;

                let flare_val = state.recipe.growth.root_flare;
                let (d2, done2) = draw_curve_widget(
                    ui,
                    panel_w,
                    "Root Buttress Flare",
                    &format!("{flare_val:.2}  (0.0–1.2)"),
                    0.14,
                    flare_val / 1.2,
                    |t| (-t * 4.2).exp() * (flare_val / 1.2).clamp(0.0, 1.0),
                );
                if let Some(v) = d2 {
                    if state.pre_drag_recipe.is_none() { state.pre_drag_recipe = Some(before_curve.clone()); }
                    state.recipe.growth.root_flare = (v * 1.2).clamp(0.0, 1.2);
                    act.changed_draft = true;
                }
                curve_done |= done2;

                let ang_val = state.recipe.growth.branch_angle_deg;
                let (d3, done3) = draw_curve_widget(
                    ui,
                    panel_w,
                    "Fork Angle vs. Height",
                    &format!("{ang_val:.0}°  (18–78°)"),
                    0.45,
                    (ang_val - 18.0) / 60.0,
                    |t| (ang_val / 90.0 * (1.0 - 0.35 * t)).clamp(0.08, 0.95),
                );
                if let Some(v) = d3 {
                    if state.pre_drag_recipe.is_none() { state.pre_drag_recipe = Some(before_curve.clone()); }
                    state.recipe.growth.branch_angle_deg = (18.0 + v * 60.0).clamp(18.0, 78.0);
                    act.changed_draft = true;
                }
                curve_done |= done3;

                let llen_val = state.recipe.foliage.leaf_length;
                let aspect = (state.recipe.foliage.leaf_width / llen_val.max(0.01)).clamp(0.05, 1.5);
                let lspan = sylva_core::LEAF_LEN_MAX - sylva_core::LEAF_LEN_MIN;
                ui.add_enabled_ui(shape_active, |ui| {
                    let (d4, done4) = draw_curve_widget(
                        ui,
                        panel_w,
                        "Leaf Scale Distribution",
                        &format!("{llen_val:.3}m  ({:.3}–{:.2})", sylva_core::LEAF_LEN_MIN, sylva_core::LEAF_LEN_MAX),
                        0.50,
                        ((llen_val - sylva_core::LEAF_LEN_MIN) / lspan).clamp(0.0, 1.0),
                        |t| (t * std::f32::consts::PI).sin().powf(0.55) * (0.45 + 0.55 * ((llen_val - sylva_core::LEAF_LEN_MIN) / lspan).clamp(0.0, 1.0)),
                    );
                    if let Some(v) = d4 {
                        if state.pre_drag_recipe.is_none() { state.pre_drag_recipe = Some(before_curve.clone()); }
                        let new_len = (sylva_core::LEAF_LEN_MIN + v * lspan).clamp(sylva_core::LEAF_LEN_MIN, sylva_core::LEAF_LEN_MAX);
                        state.recipe.foliage.leaf_length = new_len;
                        state.recipe.foliage.leaf_width = (new_len * aspect).clamp(sylva_core::LEAF_WIDTH_MIN, sylva_core::LEAF_WIDTH_MAX);
                        act.changed_draft = true;
                    }
                    curve_done |= done4;
                });
                if curve_done {
                    state.commit_drag_snapshot();
                    state.mark_carousel_dirty();
                    act.changed_hero = true;
                }
            });
        });
    }

    photo::panel(root_ui, &mut state.photo);
    draw_text_window(&ctx, state, &mut act);

    // Center 3D viewport
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(18, 22, 26))).show(root_ui, |ui| {
        let avail = ui.available_size();
        state.last_vp_size = avail;
        let img = egui::load::SizedTexture::new(vp_tex_id, EguiVec2::new(avail.x, avail.y));
        let resp = ui.add(egui::Image::new(img).sense(egui::Sense::click_and_drag()));
        if resp.dragged() {
            let d = resp.drag_delta();
            let shift = ui.input(|i| i.modifiers.shift);
            if shift || resp.dragged_by(egui::PointerButton::Middle) {
                let scale = state.orbit_dist * 0.0018;
                let right = Vec3::new(state.orbit_yaw.cos(), 0.0, -state.orbit_yaw.sin());
                state.pan_offset -= right * (d.x * scale);
                state.pan_offset.y = (state.pan_offset.y + d.y * scale).clamp(-1.0, state.last_asset.graph.height() * 1.2);
            } else {
                state.orbit_yaw -= d.x * 0.008;
                state.orbit_pitch = (state.orbit_pitch + d.y * 0.006).clamp(-0.38, 1.35);
            }
        }
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 && resp.hovered() {
            state.orbit_dist = (state.orbit_dist * (1.0 - scroll * 0.002)).clamp(0.1, 900.0);
        }
        // True 3D perspective Gardener Scissor cutting ring + crosshairs projected at y = cut_world.y!
        if state.scissor_active {
            let r = resp.rect;
            let cam = state.camera();
            let cut_y = state.scissor_cut_y_world();
            let cut_r = (state.recipe.growth.crown_radius * 1.05).max(1.2);
            let f = (cam.target - cam.eye).normalize_or(Vec3::NEG_Z);
            let s = f.cross(Vec3::Y).normalize_or(Vec3::X);
            let u = s.cross(f);
            let tan_half = (0.5 * cam.fov_y_deg.to_radians()).tan();
            let aspect = (r.width() / r.height().max(1.0)).max(0.5);
            let project = |wp: Vec3| -> Pos2 {
                let rel = wp - cam.eye;
                let cz = rel.dot(f).max(0.08);
                let nx = rel.dot(s) / (cz * tan_half * aspect);
                let ny = rel.dot(u) / (cz * tan_half);
                Pos2::new(r.center().x + nx * r.width() * 0.5, r.center().y - ny * r.height() * 0.5)
            };
            let col_ring = Color32::from_rgb(245, 78, 66);
            let segs = 40usize;
            let ring_pts: Vec<Pos2> = (0..=segs)
                .map(|i| {
                    let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                    project(Vec3::new(a.cos() * cut_r, cut_y, a.sin() * cut_r))
                })
                .collect();
            ui.painter().add(egui::Shape::line(ring_pts, Stroke::new(2.2, col_ring)));
            ui.painter().line_segment(
                [project(Vec3::new(-cut_r, cut_y, 0.0)), project(Vec3::new(cut_r, cut_y, 0.0))],
                Stroke::new(1.1, Color32::from_rgba_unmultiplied(245, 96, 82, 160)),
            );
            ui.painter().line_segment(
                [project(Vec3::new(0.0, cut_y, -cut_r)), project(Vec3::new(0.0, cut_y, cut_r))],
                Stroke::new(1.1, Color32::from_rgba_unmultiplied(245, 96, 82, 160)),
            );
            let anchor = project(Vec3::new(-cut_r, cut_y, 0.0));
            let txt = format!("PRUNE PLANE  y={cut_y:.2}m (t={:.2})", state.scissor_cut_y);
            let galley = ui.painter().layout_no_wrap(txt.clone(), egui::FontId::proportional(12.5), Color32::from_rgb(255, 178, 166));
            let pill_w = galley.size().x + 16.0;
            // Not `clamp`, which panics when the viewport is smaller than the label.
            let px = (anchor.x - pill_w * 0.65).min(r.right() - pill_w - 12.0).max(r.left() + 12.0);
            let py = (anchor.y - 46.0).min(r.bottom() - 28.0).max(r.top() + 34.0);
            let pill = Rect::from_min_size(Pos2::new(px, py), EguiVec2::new(pill_w, 21.0));
            ui.painter().rect_filled(pill, 4.0, Color32::from_rgba_unmultiplied(16, 20, 24, 224));
            ui.painter().rect_stroke(pill, 4.0, Stroke::new(1.0, col_ring), egui::StrokeKind::Inside);
            ui.painter().galley(
                Pos2::new(pill.left() + 8.0, pill.center().y - galley.size().y * 0.5),
                galley,
                Color32::from_rgb(255, 178, 166),
            );
        }
        ui.painter().rect_stroke(resp.rect, 0.0, Stroke::new(1.0, Color32::from_rgb(48, 56, 66)), egui::StrokeKind::Inside);
    });

    if act.changed_draft || act.changed_hero {
        state.refresh_dirty();
    }
    act
}

/// What the picture shows, counted on its meshes.
fn shown_msg(state: &StudioState) -> String {
    let cost = state.last_asset.traditional_cost(true);
    let level = |i: usize| cost.as_ref().and_then(|c| c.levels.get(i));
    match state.shown_level() {
        Representation::Instanced => format!("Shown: full plant, {} tris placed", fmt_commas(state.last_asset.effective_triangles())),
        Representation::Lod(i) => level(i).map_or(String::new(), |l| {
            format!("Shown: {}, {} tris, {} of them cards", l.name, fmt_commas(l.triangles), fmt_commas(l.masked_triangles))
        }),
        Representation::Impostor => "Shown: impostor, 2 tris".into(),
    }
}

/// Buttons for the plant's forms, and the distance at which an engine changes to the one shown.
fn draw_level_row(ui: &mut egui::Ui, state: &mut StudioState) {
    ui.add_space(4.0);
    ui.separator();
    ui.heading(RichText::new("Level of detail").size(13.0));
    let (levels, impostor) = state.last_asset.lods.as_ref().map_or((0, false), |l| (l.levels.len(), l.impostor_atlas.is_some()));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.level, Representation::Instanced, "Full");
        for i in 0..levels {
            ui.selectable_value(&mut state.level, Representation::Lod(i), format!("LOD{i}"));
        }
        if impostor {
            ui.selectable_value(&mut state.level, Representation::Impostor, "Impostor");
        }
    });
    let size = match state.shown_level() {
        Representation::Instanced => return,
        Representation::Lod(i) => state.last_asset.graph.lod_sizes()[i],
        Representation::Impostor => state.last_asset.graph.lod_sizes()[4],
    };
    let away = state.last_asset.drawn_height() / (2.0 * (state.camera().fov_y_deg.to_radians() * 0.5).tan() * size);
    if ui.button(format!("Go to {away:.1} m, where it takes over")).on_hover_text(format!("The plant is then {:.0}% as tall as the picture", size * 100.0)).clicked() {
        state.orbit_dist = away;
        state.pan_offset = Vec3::ZERO;
    }
}

fn draw_fields_panel(ui: &mut egui::Ui, state: &mut StudioState, act: &mut UiActions) {
    ui.add_space(2.0);
    ui.heading(RichText::new("All fields").size(15.0));
    if ui.button("Edit as text").on_hover_text("For fields that are not set yet, and everything else").clicked() {
        state.fields.text = state.recipe.to_toml().ok();
        state.fields.error.clear();
    }
    if !state.recipe.individuals.is_empty() && state.recipe.authored_seed != Some(state.seed) {
        ui.label(RichText::new("This seed draws its sizes from [individuals], not from the fields of the same name.").small().color(Color32::from_rgb(235, 185, 80)));
    }
    ui.separator();
    let held = ui.input(|i| i.pointer.any_down());
    if let Some(next) = fields::tree(ui, &state.recipe, &mut state.fields) {
        state.apply_fields(next, held, act);
    } else if state.fields_dragging && !held {
        state.fields_dragging = false;
        state.commit_drag_snapshot();
        act.changed_hero = true;
    }
}

/// The recipe as text, with what is wrong with it.
fn draw_text_window(ctx: &egui::Context, state: &mut StudioState, act: &mut UiActions) {
    let Some(mut text) = state.fields.text.take() else { return };
    let mut open = true;
    egui::Window::new("Recipe").open(&mut open).default_size([560.0, 560.0]).show(ctx, |ui| {
        if ui.button("Apply").clicked() {
            match SpeciesRecipe::from_toml(&text) {
                Ok(r) => {
                    state.fields.error.clear();
                    state.apply_fields(r, false, act);
                }
                Err(e) => state.fields.error = e.to_string(),
            }
        }
        if !state.fields.error.is_empty() {
            ui.label(RichText::new(&state.fields.error).monospace().color(Color32::from_rgb(245, 96, 86)));
        }
        egui::ScrollArea::vertical().show(ui, |ui| ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_width(f32::INFINITY).desired_rows(30)));
    });
    if open {
        state.fields.text = Some(text);
    }
}

fn human_bark_style(s: sylva_core::BarkStyle) -> &'static str {
    use sylva_core::BarkStyle as BS;
    match s {
        BS::FurrowedOak => "Furrowed Oak",
        BS::BirchLenticel => "Birch Lenticel",
        BS::WillowRidged => "Willow Ridged",
        BS::ScotsPinePlated => "Scots Pine Plated",
        BS::SpruceScaly => "Spruce Scaly",
        BS::PalmRinged => "Palm Ringed",
        BS::SmoothGrey => "Smooth Grey",
        BS::WeatheredGrey => "Weathered Grey",
        BS::GreenCulm => "Green Culm",
        BS::FibrousFern => "Fibrous Fern",
        BS::CypressFibrous => "Cypress Fibrous",
        BS::Ridged => "Ridged",
        BS::SucculentSkin => "Succulent Skin",
        BS::Mottled => "Mottled",
        BS::Ribboned => "Ribboned",
        BS::Blocky => "Blocky",
    }
}

fn human_style_name(s: StyleProfile) -> &'static str {
    match s {
        StyleProfile::NaniteRealistic => "Nanite Realistic",
        StyleProfile::RealtimeCards => "Realtime Cards",
        StyleProfile::StylizedPainterly => "Stylized Painterly",
        StyleProfile::Toon => "Toon",
        StyleProfile::LowPoly => "Low Poly",
        StyleProfile::Voxel => "Voxel",
    }
}

fn human_leaf_shape(s: sylva_core::LeafShape) -> &'static str {
    match s {
        sylva_core::LeafShape::OakLobed => "Oak Lobed",
        sylva_core::LeafShape::BirchSerrate => "Birch Serrate",
        sylva_core::LeafShape::WillowLanceolate => "Willow Lanceolate",
        sylva_core::LeafShape::PineNeedleFascicle => "Pine Fascicle",
        sylva_core::LeafShape::SpruceNeedleSpray => "Spruce Spray",
        sylva_core::LeafShape::MaplePalmate => "Maple Palmate",
        sylva_core::LeafShape::OliveNarrow => "Olive Narrow",
        sylva_core::LeafShape::BuxusOval => "Buxus Oval",
        sylva_core::LeafShape::RhododendronOblong => "Rhododendron Oblong",
        sylva_core::LeafShape::IvyLobed => "Ivy Lobed",
        sylva_core::LeafShape::CypressScale => "Cypress Scale",
    }
}

fn human_solver_name(s: sylva_core::GrowthSolver) -> &'static str {
    match s {
        sylva_core::GrowthSolver::PalubickiSelfOrg => "Palubicki Self-Organizing",
        sylva_core::GrowthSolver::ConiferWhorled => "Whorled Conifer",
        sylva_core::GrowthSolver::Excurrent => "Single Leader",
        sylva_core::GrowthSolver::Decurrent => "Spreading Crown",
        sylva_core::GrowthSolver::Palm => "Palm Frond Rosette",
        sylva_core::GrowthSolver::Fern => "Fern Circinate Frond",
        sylva_core::GrowthSolver::Shrub => "Multi-Stem Shrub / SDF",
        sylva_core::GrowthSolver::Vine => "BVH Climbing Vine",
        sylva_core::GrowthSolver::Grass => "Grass / Bamboo Culm",
        sylva_core::GrowthSolver::Herbaceous => "Herbaceous / Vogel Disc",
        sylva_core::GrowthSolver::Succulent => "Phyllotaxis Succulent",
        sylva_core::GrowthSolver::Fungi => "Fungi / Moss Colony",
        sylva_core::GrowthSolver::Deadwood => "Weathered Deadwood",
    }
}

fn draw_graph_dag_panel(ui: &mut egui::Ui, state: &mut StudioState, act: &mut UiActions) {
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.heading(RichText::new("Generator DAG").size(14.5));
        ui.label(
            RichText::new(format!("{} | {} | {:.1}ms", state.recipe.id, state.season.as_str(), state.last_asset.timings.total))
                .small()
                .color(Color32::from_rgb(150, 198, 162)),
        );
    });
    ui.horizontal(|ui| {
        let mut idx = state.species_idx;
        let short_cur = state.recipe.display_name.split(" (").next().unwrap_or(&state.recipe.display_name).to_string();
        egui::ComboBox::from_id_salt("graph_species_combo")
            .selected_text(short_cur)
            .width(146.0)
            .show_ui(ui, |ui| {
                let mut cur_fam = String::new();
                for (i, (fam, label)) in state.species_labels.iter().enumerate() {
                    if *fam != cur_fam {
                        if !cur_fam.is_empty() { ui.separator(); }
                        ui.label(RichText::new(fam.to_uppercase()).small().strong().color(Color32::from_rgb(122, 186, 138)));
                        cur_fam = fam.clone();
                    }
                    let short = label.split(" (").next().unwrap_or(label);
                    if ui.selectable_label(i == idx, short).clicked() {
                        idx = i;
                    }
                }
            });
        if idx != state.species_idx {
            let sid = state.species_ids[idx];
            if let Ok(r) = load_builtin(sid) {
                state.push_undo();
                state.recipe = r;
                state.recipe_path = None;
                state.saved_recipe_toml = state.recipe.to_toml().unwrap_or_default();
                state.dirty = false;
                state.include_impostor = sylva_core::impostor_recommended(&state.recipe, state.recipe.growth.height);
                state.sync_ui_from_recipe();
                state.mark_carousel_dirty();
                act.changed_hero = true;
                act.auto_frame = true;
            }
        }
        for (sn, lbl) in [(Season::Spring, "Spr"), (Season::Summer, "Sum"), (Season::Autumn, "Aut"), (Season::Winter, "Win")] {
            if ui.selectable_label(state.season == sn, lbl).clicked() && state.season != sn {
                state.push_undo();
                state.season = sn;
                state.recipe.season = sn;
                state.mark_carousel_dirty();
                act.changed_hero = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Seed {} | Age {:.2}", state.seed, state.age)).small().color(Color32::from_rgb(174, 198, 184)));
        if ui.small_button("New Seed").clicked() {
            state.push_undo();
            state.seed = sylva_core::splitmix64(state.seed.wrapping_add(7919)) % 99_999;
            state.recipe.default_seed = state.seed;
            state.mark_carousel_dirty();
            act.changed_hero = true;
        }
    });
    ui.separator();

    // Family-aware DAG node labels + side-channel Forces & Edits modifier branch!
    let (n0_t, n1_t, n2_t, n4_t, n6_t) = match state.recipe.solver {
        sylva_core::GrowthSolver::Fungi => ("Mycelium Base", "Stipe / Mound", "Cap & Gill Solver", "Colony Layout", "3D Sporocarps / Moss"),
        sylva_core::GrowthSolver::Palm => ("Root Bole", "Ringed Trunk", "Crownshaft", "Arching Rachises", "3D Frond Modules"),
        sylva_core::GrowthSolver::Grass => ("Rhizome Base", "Culms / Nodes", "Blade Solver", "Clump Arch", "3D Blades & Plumes"),
        sylva_core::GrowthSolver::Vine => ("Anchor Base", "Climbing Stems", "Surface Hugger", "Lateral Shoots", "3D Leaves & Racemes"),
        sylva_core::GrowthSolver::Succulent => ("Basal Rosette", "Ribbed / Fleshy Stem", "Phyllotaxis", "Areoles / Spines", "3D Succulent Geometry"),
        _ => ("Root Flare", "Trunk", "Primary Boughs", "Branches & Twigs", "3D Opaque Leaves"),
    };
    let nodes = [
        (n0_t, format!("{} flutes | flare {:.2}", state.recipe.growth.flare_lobes, state.recipe.growth.root_flare), Color32::from_rgb(138, 108, 76)),
        (n1_t, format!("r={:.2}m | {} bones", state.recipe.growth.trunk_radius, state.last_asset.graph.skeleton.len()), Color32::from_rgb(112, 86, 62)),
        (n2_t, human_solver_name(state.recipe.solver).to_string(), Color32::from_rgb(92, 128, 78)),
        ("Forces & Edits", format!("{} active edits (modifier)", state.recipe.edits.len()), Color32::from_rgb(164, 122, 72)),
        (n4_t, format!("{} total branches", state.last_asset.graph.branches.len()), Color32::from_rgb(76, 148, 86)),
        ("Twig Prototypes", format!("{}/{} active modules", state.last_asset.prototypes.len(), state.recipe.foliage.prototype_count), Color32::from_rgb(64, 164, 112)),
        (n6_t, format!("{} placed", state.last_asset.organs().len()), Color32::from_rgb(96, 192, 116)),
    ];

    let dag_w = (ui.available_width() - 8.0).max(160.0);
    let node_w = (dag_w - 32.0).max(132.0);
    let (canvas_rect, _) = ui.allocate_exact_size(EguiVec2::new(dag_w, 286.0), egui::Sense::hover());
    let mut rects = Vec::with_capacity(nodes.len());
    {
        let painter = ui.painter();
        // Precompute compact node rects so Crown Base stays completely above 1440x860 scroll fold!
        let mut node_rects: Vec<Rect> = Vec::with_capacity(nodes.len());
        for i in 0..nodes.len() {
            let y = canvas_rect.top() + 4.0 + i as f32 * 40.0;
            let x = canvas_rect.left() + 10.0 + if i == 3 { 22.0 } else { 0.0 };
            let w_card = if i == 3 { (node_w - 22.0).max(116.0) } else { node_w };
            node_rects.push(Rect::from_min_size(Pos2::new(x, y), EguiVec2::new(w_card, 32.0)));
        }
        // Pass 1: Draw all DAG connectors cleanly routed behind node cards
        let spine_col = Color32::from_rgb(96, 122, 108);
        for i in 1..nodes.len() {
            if i == 3 {
                // Dashed side-channel modifier input from Forces & Edits into Primary Boughs
                let p_src = Pos2::new(node_rects[3].center().x, node_rects[3].top());
                let p_dst = Pos2::new(node_rects[3].center().x, node_rects[2].bottom());
                let col = Color32::from_rgb(164, 122, 72);
                for s in 0..3 {
                    let a = p_src.lerp(p_dst, s as f32 / 3.0);
                    let b = p_src.lerp(p_dst, (s as f32 + 0.55) / 3.0);
                    painter.line_segment([a, b], Stroke::new(1.8, col));
                }
            } else if i == 4 {
                // Route Primary Boughs -> Branches & Twigs cleanly along the LEFT channel outside Forces & Edits!
                let x_rail = canvas_rect.left() + 4.0;
                let p0 = Pos2::new(node_rects[2].left() + 14.0, node_rects[2].bottom());
                let p1 = Pos2::new(x_rail, node_rects[2].bottom() + 6.0);
                let p2 = Pos2::new(x_rail, node_rects[4].top() - 6.0);
                let p3 = Pos2::new(node_rects[4].left() + 14.0, node_rects[4].top());
                painter.add(egui::Shape::line(vec![p0, p1, p2, p3], Stroke::new(2.0, spine_col)));
            } else {
                let p0 = Pos2::new(node_rects[i - 1].center().x, node_rects[i - 1].bottom());
                let p1 = Pos2::new(node_rects[i].center().x, node_rects[i].top());
                painter.line_segment([p0, p1], Stroke::new(2.0, spine_col));
            }
        }
        // Pass 2: Paint node cards cleanly on top
        for (i, (title, sub, accent)) in nodes.iter().enumerate() {
            let rect = node_rects[i];
            let selected = state.selected_dag_node == i;
            let fill = if selected { Color32::from_rgb(44, 58, 52) } else { Color32::from_rgb(34, 40, 47) };
            let border = if selected { Color32::from_rgb(132, 224, 140) } else { *accent };
            painter.rect_filled(rect, 6.0, fill);
            painter.rect_stroke(rect, 6.0, Stroke::new(if selected { 2.0 } else { 1.2 }, border), egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(rect.left() + 12.0, rect.center().y), 4.0, *accent);
            painter.text(Pos2::new(rect.left() + 24.0, rect.top() + 3.0), egui::Align2::LEFT_TOP, *title, egui::FontId::proportional(12.0), Color32::from_rgb(232, 240, 234));
            painter.text(Pos2::new(rect.left() + 24.0, rect.top() + 17.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(9.5), Color32::from_rgb(174, 190, 180));
            rects.push((i, rect));
        }
    }
    for (i, rect) in rects {
        if ui.put(rect, egui::Label::new("").sense(egui::Sense::click())).clicked() {
            state.selected_dag_node = i;
        }
    }

    // Live editable Node Inspector bound to selected DAG node!
    ui.separator();
    let sel_title = nodes.get(state.selected_dag_node).map(|n| n.0).unwrap_or("Node");
    ui.heading(RichText::new(format!("{sel_title} Properties")).size(13.0).color(Color32::from_rgb(142, 218, 152)));
    // Pre-mutation snapshot so Undo/Redo restores the TRUE value prior to drag or typed edit!
    let before_dag = state.recipe.clone();
    let mut any_drag = false;
    let mut any_stop = false;
    let mut any_typed = false;
    let mut any_button_commit = false;
    let track = |resp: egui::Response, d: &mut bool, s: &mut bool, ty: &mut bool| {
        if resp.dragged() && resp.changed() { *d = true; }
        if resp.drag_stopped() { *s = true; }
        if resp.changed() && !resp.dragged() { *ty = true; }
    };
    match state.selected_dag_node {
        0 => {
            track(ui.add(slider(&mut state.recipe.growth.root_flare, 0.0..=1.2).text("Flare")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.flare_lobes, 3..=12).text("Lobes")), &mut any_drag, &mut any_stop, &mut any_typed);
        }
        1 => {
            track(ui.add(slider(&mut state.recipe.growth.trunk_radius, 0.05..=1.2).text("Radius (m)")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.pipe_exponent, 2.0..=2.6).text("Pipe Exp")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.bark.displacement_amp, 0.0..=0.08).fixed_decimals(3).text("Bark Disp")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.bark.roughness, 0.25..=1.0).fixed_decimals(2).text("Bark Rough")), &mut any_drag, &mut any_stop, &mut any_typed);
        }
        2 => {
            let ar = ui.add(slider(&mut state.age, sylva_core::AGE_MIN..=sylva_core::AGE_MAX).fixed_decimals(2).text("Age"));
            if ar.dragged() && ar.changed() { state.recipe.age = state.age; any_drag = true; }
            if ar.drag_stopped() { state.recipe.age = state.age; any_stop = true; }
            if ar.changed() && !ar.dragged() { state.recipe.age = state.age; any_typed = true; }
            let real_h = state.last_asset.graph.height();
            track(ui.add(slider(&mut state.recipe.growth.height, 0.25..=32.0).fixed_decimals(2).text(format!("H (apex {real_h:.1}m)"))).on_hover_text("Target scaffold height; parentheses show realized apex height including crown overshoot."), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.branch_angle_deg, 18.0..=78.0).fixed_decimals(2).text("Angle (deg)")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.gnarl, 0.0..=1.0).fixed_decimals(2).text("Gnarl")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.apical_dominance, 0.1..=0.95).fixed_decimals(2).text("Apical")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.phototropism, 0.0..=1.0).fixed_decimals(2).text("Phototrop.")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.gravitropism, -0.5..=0.8).fixed_decimals(2).text("Gravitrop.")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.crown_radius, 0.12..=14.0).fixed_decimals(2).text("Crown Rad (m)")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.crown_base, 0.0..=0.92).fixed_decimals(2).text("Crown Base")), &mut any_drag, &mut any_stop, &mut any_typed);
        }
        3 => {
            ui.label(RichText::new(format!("Active edits: {}", state.recipe.edits.len())).small());
            ui.horizontal(|ui| {
                if ui.button("+ Prune").clicked() {
                    state.push_undo();
                    state.recipe.edits.push(EditOp::PrunePlane {
                        lineage: "0".into(), t: state.scissor_cut_y, plane_normal: [0.0, 1.0, 0.0],
                        spawn_regrowth: state.spawn_regrowth, emit_debris: state.emit_debris,
                    });
                    any_button_commit = true;
                }
                if ui.button("+ Topiary").clicked() {
                    state.push_undo();
                    let h = state.last_asset.graph.height() * 0.5;
                    let r = (state.recipe.growth.crown_radius * 0.72).max(0.8);
                    state.recipe.edits.push(EditOp::ForceVolume {
                        kind: sylva_core::ForceVolumeKind::TopiarySdf, center: [0.0, h, 0.0], half_extents: [r, h * 0.7, r],
                    });
                    any_button_commit = true;
                }
                if !state.recipe.edits.is_empty() && ui.button("Clear").clicked() {
                    state.push_undo();
                    state.recipe.edits.clear();
                    any_button_commit = true;
                }
            });
        }
        4 => {
            track(ui.add(slider(&mut state.recipe.growth.max_branches, 80..=800).text("Max Br.")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.growth.self_prune_light, 0.05..=0.6).text("Prune Light")), &mut any_drag, &mut any_stop, &mut any_typed);
        }
        5 => {
            track(ui.add(slider(&mut state.recipe.foliage.prototype_count, 4..=32).text("Proto Count")), &mut any_drag, &mut any_stop, &mut any_typed);
            track(ui.add(slider(&mut state.recipe.foliage.twig_length, 0.35..=2.2).text("Twig Len (m)")), &mut any_drag, &mut any_stop, &mut any_typed);
        }
        _ => {
            let shape_active = state.recipe.is_tree() || matches!(state.recipe.solver, sylva_core::GrowthSolver::Shrub | sylva_core::GrowthSolver::Vine);
            let dr = ui.add(slider(&mut state.canopy_density, sylva_core::CANOPY_DENSITY_MIN..=sylva_core::CANOPY_DENSITY_MAX).text("Density"));
            if dr.dragged() && dr.changed() { state.recipe.foliage.canopy_density = state.canopy_density; any_drag = true; }
            if dr.drag_stopped() { state.recipe.foliage.canopy_density = state.canopy_density; any_stop = true; }
            if dr.changed() && !dr.dragged() { state.recipe.foliage.canopy_density = state.canopy_density; any_typed = true; }
            ui.add_enabled_ui(shape_active, |ui| {
                ui.checkbox(&mut state.lock_leaf_aspect, "Lock Aspect")
                    .on_hover_text("Keep Leaf Len / Leaf Width aspect ratio locked while adjusting either slider");
                let prev_ll = state.recipe.foliage.leaf_length;
                let prev_lw = state.recipe.foliage.leaf_width;
                let r_ll = ui.add(slider(&mut state.recipe.foliage.leaf_length, sylva_core::LEAF_LEN_MIN..=sylva_core::LEAF_LEN_MAX).text("Leaf Len (m)"));
                if r_ll.changed() && state.lock_leaf_aspect && prev_ll > 1e-4 {
                    let ratio = state.recipe.foliage.leaf_length / prev_ll;
                    state.recipe.foliage.leaf_width = (state.recipe.foliage.leaf_width * ratio)
                        .clamp(sylva_core::LEAF_WIDTH_MIN, sylva_core::LEAF_WIDTH_MAX);
                }
                track(r_ll, &mut any_drag, &mut any_stop, &mut any_typed);
                let r_lw = ui.add(slider(&mut state.recipe.foliage.leaf_width, sylva_core::LEAF_WIDTH_MIN..=sylva_core::LEAF_WIDTH_MAX).text("Leaf Width (m)"));
                if r_lw.changed() && state.lock_leaf_aspect && prev_lw > 1e-4 {
                    let ratio = state.recipe.foliage.leaf_width / prev_lw;
                    state.recipe.foliage.leaf_length = (state.recipe.foliage.leaf_length * ratio)
                        .clamp(sylva_core::LEAF_LEN_MIN, sylva_core::LEAF_LEN_MAX);
                }
                track(r_lw, &mut any_drag, &mut any_stop, &mut any_typed);
            });
            let is_conifer = state.recipe.solver == sylva_core::GrowthSolver::ConiferWhorled;
            if is_conifer {
                track(ui.add(slider(&mut state.recipe.foliage.cone_chance, 0.0..=1.0).fixed_decimals(2).text("Cone Chance")), &mut any_drag, &mut any_stop, &mut any_typed);
            }
            let lin_to_srgb_u8 = |v: f32| -> u8 {
                let c = v.clamp(0.0, 1.0);
                let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
                (s.clamp(0.0, 1.0) * 255.0).round() as u8
            };
            let srgb_u8_to_lin = |b: u8| -> f32 {
                let s = b as f32 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            let mut sss_rgb = [
                lin_to_srgb_u8(state.recipe.foliage.sss_color[0]),
                lin_to_srgb_u8(state.recipe.foliage.sss_color[1]),
                lin_to_srgb_u8(state.recipe.foliage.sss_color[2]),
            ];
            ui.horizontal(|ui| {
                ui.label("SSS Color");
                let sr = ui.color_edit_button_srgb(&mut sss_rgb);
                if sr.changed() {
                    if state.pre_drag_recipe.is_none() {
                        state.pre_drag_recipe = Some(before_dag.clone());
                    }
                    state.recipe.foliage.sss_color = [
                        srgb_u8_to_lin(sss_rgb[0]),
                        srgb_u8_to_lin(sss_rgb[1]),
                        srgb_u8_to_lin(sss_rgb[2]),
                    ];
                    state.refresh_dirty();
                    state.mark_carousel_dirty();
                    any_drag = true;
                }
                if sr.lost_focus() && state.pre_drag_recipe.is_some() {
                    any_stop = true;
                }
            });
        }
    }
    if any_drag {
        if state.pre_drag_recipe.is_none() {
            state.pre_drag_recipe = Some(before_dag.clone());
        }
        act.changed_draft = true;
    }
    if any_stop {
        state.commit_drag_snapshot();
        state.mark_carousel_dirty();
        act.changed_hero = true;
    } else if any_typed {
        state.undo_stack.push(before_dag);
        if state.undo_stack.len() > 40 { state.undo_stack.remove(0); }
        state.redo_stack.clear();
        state.dirty = true;
        state.mark_carousel_dirty();
        act.changed_hero = true;
    }
    if any_button_commit {
        state.mark_carousel_dirty();
        act.changed_hero = true;
    }
}

fn draw_curve_widget(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    readout: &str,
    handle_x: f32,
    cur_norm: f32,
    f: impl Fn(f32) -> f32,
) -> (Option<f32>, bool) {
    ui.allocate_ui(EguiVec2::new(width, 16.0), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).small().color(Color32::from_rgb(198, 212, 202)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(readout).small().color(Color32::from_rgb(142, 168, 152)));
            });
        });
    });
    let widget_h = if ui.clip_rect().height() < 700.0 { 32.0 } else { 54.0 };
    let (rect, resp) = ui.allocate_exact_size(EguiVec2::new(width, widget_h), egui::Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, Color32::from_rgb(20, 24, 29));
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_rgb(48, 58, 66)), egui::StrokeKind::Inside);
    p.line_segment([Pos2::new(rect.left() + 8.0, rect.center().y), Pos2::new(rect.right() - 8.0, rect.center().y)], Stroke::new(0.6, Color32::from_rgb(40, 48, 54)));
    let mut pts = Vec::with_capacity(24);
    for i in 0..24 {
        let t = i as f32 / 23.0;
        let y = f(t).clamp(0.0, 1.0);
        pts.push(Pos2::new(
            rect.left() + 8.0 + t * (rect.width() - 16.0),
            rect.bottom() - 8.0 - y * (rect.height() - 16.0),
        ));
    }
    p.add(egui::Shape::line(pts, Stroke::new(2.0, Color32::from_rgb(122, 214, 134))));
    // Snap handle dot directly ON the rendered curve f(handle_x)!
    let hx_n = handle_x.clamp(0.05, 0.95);
    let hx = rect.left() + 8.0 + hx_n * (rect.width() - 16.0);
    let hy = rect.bottom() - 8.0 - f(hx_n).clamp(0.0, 1.0) * (rect.height() - 16.0);
    p.circle_filled(Pos2::new(hx, hy), 4.2, Color32::from_rgb(186, 246, 194));
    p.circle_stroke(Pos2::new(hx, hy), 4.2, Stroke::new(1.0, Color32::from_rgb(28, 42, 32)));
    ui.add_space(3.0);
    // Zero-jump relative dragging from `cur_norm` (Shift = fine 0.25x precision, dbl-click = reset!)
    let mut val = if resp.double_clicked() {
        Some(0.5)
    } else if resp.dragged() {
        let dy = resp.drag_delta().y;
        if dy.abs() > 0.01 {
            let fine = if ui.input(|i| i.modifiers.shift) { 0.25 } else { 1.0 };
            let track_h = (rect.height() - 16.0).max(24.0);
            Some((cur_norm - (dy * fine) / track_h).clamp(0.0, 1.0))
        } else {
            None
        }
    } else {
        None
    };
    let done = resp.drag_stopped() || resp.double_clicked();
    if resp.hovered() {
        let _ = &mut val;
        resp.on_hover_text(format!("{label}: {readout} (Drag Y / Shift=fine / Dbl-Click=reset)"));
    }
    (val, done)
}

fn build_lab_gpu_asset(renderer: &SylvaRenderer, asset: &GeneratedAsset, idx: usize) -> (GpuAsset, Camera) {
    let proto = asset.prototypes.get(idx).or_else(|| asset.prototypes.first()).cloned();
    let mut lab = GeneratedAsset {
        species_id: asset.species_id.clone(),
        display_name: asset.display_name.clone(),
        seed: asset.seed,
        season: asset.season,
        graph: sylva_core::PlantGraph::default(),
        skeleton_mesh: sylva_core::MeshData::default(),
        proxy_mesh: sylva_core::MeshData::default(),
        prototypes: Vec::new(),
        textures: asset.textures.clone(),
        bark_tint: asset.bark_tint,
        bark_upper_tint: asset.bark_upper_tint,
        leaf_tint: asset.leaf_tint,
        leaf_sss_tint: asset.leaf_sss_tint,
        bark_roughness: asset.bark_roughness,
        leaf_roughness: asset.leaf_roughness,
        timings: asset.timings.clone(),
        debris_mesh: sylva_core::MeshData::default(),
        lods: None,
        wind: Default::default(),
    };
    let mut cam = Camera {
        eye: Vec3::new(0.85, 0.82, 0.92),
        target: Vec3::new(0.0, 0.56, 0.0),
        fov_y_deg: 38.0,
    };
    if let Some(p) = proto {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        for m in [&p.wood, &p.foliage, &p.accent] {
            for &pos in &m.positions {
                if pos.is_finite() {
                    bmin = bmin.min(pos);
                    bmax = bmax.max(pos);
                }
            }
        }
        if bmin.x.is_finite() && bmax.x.is_finite() {
            let center = (bmin + bmax) * 0.5;
            let ext = (bmax - bmin).max(Vec3::splat(0.15));
            let radius = ext.length() * 0.5;
            let dist = (radius / (38.0f32.to_radians() * 0.5).sin()).max(0.28) * 0.44;
            cam = Camera {
                eye: center + Vec3::new(dist * 0.62, dist * 0.36, dist * 0.72),
                target: center,
                fov_y_deg: 38.0,
            };
        }
        lab.skeleton_mesh = p.wood.clone();
        lab.debris_mesh = sylva_core::MeshData::default();
        lab.prototypes = vec![sylva_core::PrototypeMesh {
            name: p.name,
            wood: sylva_core::MeshData::default(),
            foliage: p.foliage,
            accent: p.accent,
            stem: p.stem,
        }];
        lab.graph.organs = sylva_core::OrganInstanceTable::default();
        lab.graph.organs.push(
            sylva_core::LineageId::root(1),
            sylva_core::ProtoId(0),
            sylva_core::BranchId(0),
            0.0,
            Vec3::ZERO,
            glam::Quat::IDENTITY,
            Vec3::ONE,
            1.0,
            0.5,
            0.0,
            1.0,
            sylva_core::BoneId::INVALID,
        );
        lab.graph.bounds_min = bmin;
        lab.graph.bounds_max = bmax;
    }
    (renderer.upload_asset(&lab), cam)
}

fn run_snapshot(recipe: SpeciesRecipe, mode: &str, args: &Args, out_path: &PathBuf) -> Result<()> {
    let renderer = SylvaRenderer::new_headless_display()?;
    // Pre-warm procedural texture cache once so snapshot UI reflects true interactive cached timings!
    let _ = sylva_mesh::textures::bake_textures(&recipe, recipe.season, recipe.default_seed, 512);
    let mut state = StudioState::new(recipe, mode);
    state.start_with(args)?;
    if mode == "sculpt" {
        state.push_undo();
        state.recipe.edits.push(EditOp::PrunePlane {
            lineage: "0".into(),
            t: 0.62,
            plane_normal: [0.0, 1.0, 0.0],
            spawn_regrowth: true,
            emit_debris: true,
        });
        state.refresh_dirty();
        state.scissor_cut_y = 0.62;
        state.last_asset = generate_sync(
            &state.recipe,
            state.seed,
            state.age,
            state.season,
            state.canopy_density,
            state.style,
            false,
        );
        state.frame_camera();
    }
    if mode == "seed_carousel" {
        for i in 1..6 {
            let g = grow_plant(&state.recipe.individual(state.carousel_seeds[i]), state.carousel_seeds[i], state.age, state.season);
            state.carousel_stats[i] = (g.organs.len(), g.height());
            state.carousel_thumbs[i] = build_seed_thumb(&g);
        }
        state.carousel_dirty = false;
    }

    // Twice the pixels of the window's layout, as on a high-density screen, so small text stays readable.
    const SCALE: u32 = 2;
    let win_w = 1440u32;
    let win_h = 860u32;
    let vp_w = (win_w - 278 - if state.show_right_panel { 295 } else { 0 } - if state.photo.show { photo::WIDTH as u32 } else { 0 }).max(400);
    let vp_h = (win_h - 65 - if state.show_bottom_drawer { 140 } else { 0 }).max(320);

    let gpu = renderer.upload_asset(&state.last_asset);
    let vp_target = renderer.create_target(vp_w * SCALE, vp_h * SCALE);
    renderer.render_to_target(&gpu, &state.camera(), &vp_target, &state.scene_settings(1.0));

    // Match Leaf / Prototype Lab target aspect ratio EXACTLY to draw_studio_ui() (zero stretch!)
    let est_panel_w = 295.0f32 - 22.0;
    let est_lab_h = lab_viewport_height(est_panel_w, state.show_bottom_drawer);
    let lab_target = renderer.create_target(
        (est_panel_w * 2.0).round().max(128.0) as u32,
        (est_lab_h * 2.0).round().max(64.0) as u32,
    );
    let (lab_gpu, lab_cam) = build_lab_gpu_asset(&renderer, &state.last_asset, 0);
    state.lab_cam_dist = (lab_cam.eye - lab_cam.target).length().max(0.05);
    state.lab_cam_fov_deg = lab_cam.fov_y_deg;
    let lab_settings = RenderSceneSettings {
        show_mannequin: false,
        show_ground: false,
        dark_backdrop: true,
        ..Default::default()
    };
    renderer.render_to_target(&lab_gpu, &lab_cam, &lab_target, &lab_settings);

    let egui_ctx = egui::Context::default();
    egui_ctx.set_pixels_per_point(SCALE as f32);
    let mut egui_r = egui_wgpu::Renderer::new(
        &renderer.device,
        wgpu::TextureFormat::Rgba8Unorm,
        egui_wgpu::RendererOptions::default(),
    );
    let vp_tex_id = egui_r.register_native_texture(&renderer.device, &vp_target.color_view, wgpu::FilterMode::Linear);
    let lab_tex_id = egui_r.register_native_texture(&renderer.device, &lab_target.color_view, wgpu::FilterMode::Linear);

    let raw_input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, EguiVec2::new(win_w as f32, win_h as f32))),
        ..Default::default()
    };

    let mut deltas_acc = Vec::new();
    let mut out1 = egui_ctx.run_ui(raw_input.clone(), |ui| {
        let _ = draw_studio_ui(ui, &mut state, vp_tex_id, Some(lab_tex_id));
    });
    for (id, ds) in std::mem::take(&mut out1.textures_delta.set) {
        deltas_acc.extend(ds.into_iter().map(|d| (id, d)));
    }
    // One picture is drawn, so nothing has to be freed.
    out1.textures_delta.clear();
    let mut full_out = egui_ctx.run_ui(raw_input, |ui| {
        let _ = draw_studio_ui(ui, &mut state, vp_tex_id, Some(lab_tex_id));
    });
    for (id, ds) in std::mem::take(&mut full_out.textures_delta.set) {
        deltas_acc.extend(ds.into_iter().map(|d| (id, d)));
    }
    // One picture is drawn, so nothing has to be freed.
    full_out.textures_delta.clear();
    let clipped = egui_ctx.tessellate(full_out.shapes, SCALE as f32);
    let (out_w, out_h) = (win_w * SCALE, win_h * SCALE);
    let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [out_w, out_h], pixels_per_point: SCALE as f32 };
    for (id, delta) in &deltas_acc {
        egui_r.update_texture(&renderer.device, &renderer.queue, *id, delta);
    }

    let out_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ui_snapshot"),
        size: wgpu::Extent3d { width: out_w, height: out_h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let out_view = out_tex.create_view(&Default::default());
    let mut enc = renderer.device.create_command_encoder(&Default::default());
    egui_r.update_buffers(&renderer.device, &renderer.queue, &mut enc, &clipped, &screen);
    {
        let rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("egui_snapshot_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &out_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.08, g: 0.09, b: 0.11, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            ..Default::default()
        });
        let mut rp = rp.forget_lifetime();
        egui_r.render(&mut rp, &clipped, &screen);
    }
    renderer.queue.submit(Some(enc.finish()));
    let img: RgbaImage = renderer.read_texture_to_image(&out_tex, out_w, out_h)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    img.save(out_path).with_context(|| format!("save {}", out_path.display()))?;
    println!("Saved UI snapshot ({mode}) -> {}", out_path.display());
    Ok(())
}

/// Minimal stdio JSON-RPC 2.0 MCP server enabling AI-agent editing & exporting of Sylva recipes.
fn run_mcp_server(initial_recipe: SpeciesRecipe) -> Result<()> {
    let mut recipe = initial_recipe;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "error": { "code": -32700, "message": e.to_string() },
                    "id": null
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };
        if req.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
            let err_resp = serde_json::json!({
                "jsonrpc": "2.0",
                "error": { "code": -32600, "message": "Invalid Request: jsonrpc must be '2.0'" },
                "id": req.get("id").cloned().unwrap_or(serde_json::Value::Null)
            });
            writeln!(out, "{err_resp}")?;
            out.flush()?;
            continue;
        }
        let id = match req.get("id") {
            Some(v) if v.is_null() || v.is_string() || v.is_number() => v.clone(),
            Some(_) => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "error": { "code": -32600, "message": "Invalid Request: id must be string, number, or null" },
                    "id": null
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
            // JSON-RPC 2.0 notifications carry no `id` and MUST NOT receive a response!
            None => continue,
        };
        let method = match req.get("method").and_then(|m| m.as_str()) {
            Some(m) => m,
            None => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "error": { "code": -32600, "message": "Invalid Request: method must be a string" },
                    "id": id
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };
        let params = req.get("params").cloned().unwrap_or(serde_json::Value::Object(Default::default()));

        let result = match method {
            "initialize" => serde_json::json!({
                "protocolVersion": "2024-11-05",
                "serverInfo": { "name": "sylva-studio", "version": "0.2.0" },
                "capabilities": { "tools": {} }
            }),
            "tools/list" => serde_json::json!({
                "tools": [
                    {
                        "name": "list_species",
                        "description": "List the built-in species IDs",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "get_recipe",
                        "description": "Return active TOML recipe",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "get_stats",
                        "description": "Generate active asset and return triangle/bone/prototype/height stats",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "save_recipe",
                        "description": "Save active TOML recipe to disk",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "out": { "type": "string" } }
                        }
                    },
                    {
                        "name": "set_params",
                        "description": "Mutate species/seed/age/season/density/height/crown_radius/target/style",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "species": { "type": "string" },
                                "seed": { "type": "integer" },
                                "age": { "type": "number" },
                                "season": { "type": "string", "enum": ["spring", "summer", "autumn", "fall", "winter"] },
                                "density": { "type": "number" },
                                "height": { "type": "number" },
                                "crown_radius": { "type": "number" },
                                "target": { "type": "string", "enum": ["standard", "lod", "ue5.7"] },
                                "style": { "type": "string", "enum": ["nanite_realistic", "realtime_cards", "stylized_painterly", "toon", "low_poly", "voxel"] }
                            }
                        }
                    },
                    {
                        "name": "clear_edits",
                        "description": "Clear all declarative [[edits]] on the active recipe",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "add_edit",
                        "description": "Append a prune_plane, force_volume, or guide_spline edit",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "kind": { "type": "string", "enum": ["prune_plane", "force_volume", "guide_spline"] },
                                "target_role": { "type": "string" },
                                "strength": { "type": "number" },
                                "points": { "type": "array" },
                                "volume_kind": { "type": "string", "enum": ["topiary_sdf", "repel_box", "attract_sphere"] },
                                "t": { "type": "number" },
                                "spawn_regrowth": { "type": "boolean" },
                                "emit_debris": { "type": "boolean" },
                                "center": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                                "half_extents": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } }
                            }
                        }
                    },
                    {
                        "name": "list_edits",
                        "description": "List all active declarative [[edits]] on the current recipe",
                        "inputSchema": { "type": "object", "properties": {} }
                    },
                    {
                        "name": "remove_edit",
                        "description": "Remove one edit op by zero-based index from the current recipe",
                        "inputSchema": {
                            "type": "object",
                            "required": ["index"],
                            "properties": { "index": { "type": "integer", "minimum": 0 } }
                        }
                    },
                    {
                        "name": "export_usd",
                        "description": "Export layered USD package (512px-8K, standard/lod/ue5.7)",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "out": { "type": "string" },
                                "target": { "type": "string", "enum": ["standard", "lod", "ue5.7"] },
                                "tex_res": { "type": "integer" },
                                "usdz": { "type": "boolean" },
                                "no_impostor": { "type": "boolean" },
                                "force_impostor": { "type": "boolean" },
                                "write_sync_marker": { "type": "boolean" }
                            }
                        }
                    }
                ]
            }),
            "tools/call" => {
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(serde_json::Value::Object(Default::default()));
                let (payload, is_err) = match name {
                    "list_species" => (serde_json::json!({ "species": list_builtin_ids() }), false),
                    "get_recipe" => match recipe.to_toml() {
                        Ok(toml_s) => (serde_json::json!({ "toml": toml_s }), false),
                        Err(e) => (serde_json::json!({ "ok": false, "error": e.to_string() }), true),
                    },
                    "get_stats" => {
                        let g = grow_plant(&recipe, recipe.default_seed, recipe.age, recipe.season);
                        let asset = mesh_plant(g, &recipe, recipe.season, MeshOptions::hero_with_tex(512), 0.0);
                        let alpha_tris = if recipe.style == StyleProfile::RealtimeCards {
                            asset
                                .lods
                                .as_ref()
                                .filter(|l| l.uses_alpha_cards)
                                .and_then(|l| l.levels.first())
                                .map(|lvl| {
                                    lvl.mesh
                                        .indices
                                        .as_chunks::<3>().0.iter()
                                        .filter(|t| lvl.mesh.mat_ids.get(t[0] as usize).copied().unwrap_or(0) == 1)
                                        .count()
                                })
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        (serde_json::json!({
                            "ok": true,
                            "species": recipe.id,
                            "height_m": asset.graph.height(),
                            "effective_tris": asset.effective_triangles(),
                            "unique_tris": asset.unique_triangles(),
                            "alpha_masked_tris": alpha_tris,
                            "branches": asset.graph.branches.len(),
                            "edits": recipe.edits.len(),
                            "prototypes": asset.prototypes.len(),
                            "bones": asset.graph.skeleton.len(),
                            "instances": asset.organs().len()
                        }), false)
                    }
                    "save_recipe" => {
                        let out_p = args.get("out").and_then(|v| v.as_str()).unwrap_or("out/recipe.toml");
                        if out_p.trim().is_empty() {
                            (serde_json::json!({ "ok": false, "code": -32602, "error": "out must be non-empty" }), true)
                        } else {
                            if let Some(parent) = std::path::Path::new(out_p).parent()
                                && !parent.as_os_str().is_empty() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                            match recipe.to_toml().map_err(|e| e.to_string()).and_then(|s| std::fs::write(out_p, s).map_err(|e| e.to_string())) {
                                Ok(()) => (serde_json::json!({ "ok": true, "path": out_p }), false),
                                Err(e) => (serde_json::json!({ "ok": false, "error": e }), true),
                            }
                        }
                    }
                    "clear_edits" => {
                        recipe.edits.clear();
                        (serde_json::json!({ "ok": true, "edit_count": 0 }), false)
                    }
                    "set_params" => {
                        let mut next = recipe.clone();
                        let mut err_msg: Option<String> = None;
                        let mut edits_cleared = false;
                        if let Some(sp_v) = args.get("species") {
                            match sp_v.as_str() {
                                Some(sp) => match load_builtin(sp) {
                                    Ok(r) => {
                                        edits_cleared = !next.edits.is_empty();
                                        next = r;
                                    }
                                    Err(_) => err_msg = Some(format!("unknown species '{sp}'")),
                                },
                                None => err_msg = Some("species must be a string".into()),
                            }
                        }
                        if err_msg.is_none()
                            && let Some(sn_v) = args.get("season") {
                                match sn_v.as_str() {
                                    Some("spring") => next.season = Season::Spring,
                                    Some("summer") => next.season = Season::Summer,
                                    Some("autumn") | Some("fall") => next.season = Season::Autumn,
                                    Some("winter") => next.season = Season::Winter,
                                    Some(other) => err_msg = Some(format!("invalid season '{other}'")),
                                    None => err_msg = Some("season must be a string".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(sd_v) = args.get("seed") {
                                match sd_v.as_u64() {
                                    Some(sd) => next.default_seed = sd,
                                    None => err_msg = Some("seed must be a non-negative integer".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(ag_v) = args.get("age") {
                                match ag_v.as_f64() {
                                    Some(ag) => next.age = (ag as f32).clamp(sylva_core::AGE_MIN, sylva_core::AGE_MAX),
                                    None => err_msg = Some("age must be a number".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(dn_v) = args.get("density") {
                                match dn_v.as_f64() {
                                    Some(dn) => next.foliage.canopy_density = (dn as f32).clamp(sylva_core::CANOPY_DENSITY_MIN, sylva_core::CANOPY_DENSITY_MAX),
                                    None => err_msg = Some("density must be a number".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(ht_v) = args.get("height") {
                                match ht_v.as_f64() {
                                    Some(ht) => next.growth.height = (ht as f32).clamp(0.15, 32.0),
                                    None => err_msg = Some("height must be a number".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(cr_v) = args.get("crown_radius") {
                                match cr_v.as_f64() {
                                    Some(cr) => next.growth.crown_radius = (cr as f32).clamp(0.12, 14.0),
                                    None => err_msg = Some("crown_radius must be a number".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(tv) = args.get("target") {
                                match tv.as_str().and_then(TargetProfile::parse) {
                                    Some(t) => next.target = t,
                                    None => err_msg = Some("invalid target (expected standard/lod/ue5.7)".into()),
                                }
                            }
                        if err_msg.is_none()
                            && let Some(sv) = args.get("style") {
                                match sv.as_str().map(|s| s.to_ascii_lowercase()).as_deref() {
                                    Some("nanite_realistic") | Some("realistic") => next.style = StyleProfile::NaniteRealistic,
                                    Some("realtime_cards") | Some("cards") => next.style = StyleProfile::RealtimeCards,
                                    Some("stylized_painterly") | Some("painterly") => next.style = StyleProfile::StylizedPainterly,
                                    Some("toon") => next.style = StyleProfile::Toon,
                                    Some("low_poly") | Some("lowpoly") => next.style = StyleProfile::LowPoly,
                                    Some("voxel") => next.style = StyleProfile::Voxel,
                                    _ => err_msg = Some("invalid style".into()),
                                }
                            }
                        if let Some(msg) = err_msg {
                            (serde_json::json!({ "ok": false, "code": -32602, "error": msg }), true)
                        } else {
                            recipe = next;
                            (serde_json::json!({ "ok": true, "species": recipe.id, "seed": recipe.default_seed, "age": recipe.age, "season": recipe.season.as_str(), "density": recipe.foliage.canopy_density, "edits_cleared": edits_cleared }), false)
                        }
                    }
                    "add_edit" => {
                        let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("prune_plane");
                        match kind {
                            "force_volume" => {
                                let h = recipe.growth.height * 0.5;
                                let r = (recipe.growth.crown_radius * 0.72).max(0.8);
                                let vol_kind_str = args.get("volume_kind").and_then(|v| v.as_str()).unwrap_or("topiary_sdf");
                                let vol_kind_opt = match vol_kind_str {
                                    "topiary_sdf" => Some(sylva_core::ForceVolumeKind::TopiarySdf),
                                    "repel_box" => Some(sylva_core::ForceVolumeKind::RepelBox),
                                    "attract_sphere" => Some(sylva_core::ForceVolumeKind::AttractSphere),
                                    _ => None,
                                };
                                if let Some(vol_kind) = vol_kind_opt {
                                    let parse_v3 = |key: &str, d: [f32; 3]| -> Result<[f32; 3], String> {
                                        let Some(val) = args.get(key) else { return Ok(d); };
                                        let Some(a) = val.as_array() else { return Err(format!("{key} must be a 3-element numeric array")); };
                                        if a.len() != 3 { return Err(format!("{key} must have exactly 3 elements")); }
                                        let x = a[0].as_f64().ok_or_else(|| format!("{key}[0] must be a number"))? as f32;
                                        let y = a[1].as_f64().ok_or_else(|| format!("{key}[1] must be a number"))? as f32;
                                        let z = a[2].as_f64().ok_or_else(|| format!("{key}[2] must be a number"))? as f32;
                                        Ok([x, y, z])
                                    };
                                    match (parse_v3("center", [0.0, h, 0.0]), parse_v3("half_extents", [r, h * 0.7, r])) {
                                        (Ok(center), Ok(half_extents)) => {
                                            recipe.edits.push(EditOp::ForceVolume { kind: vol_kind, center, half_extents });
                                            (serde_json::json!({ "ok": true, "edit_count": recipe.edits.len(), "kind": kind, "volume_kind": vol_kind.as_str() }), false)
                                        }
                                        (Err(e), _) | (_, Err(e)) => (serde_json::json!({ "ok": false, "code": -32602, "error": e }), true),
                                    }
                                } else {
                                    (serde_json::json!({ "ok": false, "code": -32602, "error": format!("invalid volume_kind '{vol_kind_str}'") }), true)
                                }
                            }
                            "prune_plane" => {
                                let t_res = match args.get("t") {
                                    None => Ok(0.5f32),
                                    Some(v) => v.as_f64().map(|x| (x as f32).clamp(0.08, 0.95)).ok_or("t must be a number"),
                                };
                                let reg_res = match args.get("spawn_regrowth") {
                                    None => Ok(true),
                                    Some(v) => v.as_bool().ok_or("spawn_regrowth must be a boolean"),
                                };
                                let deb_res = match args.get("emit_debris") {
                                    None => Ok(true),
                                    Some(v) => v.as_bool().ok_or("emit_debris must be a boolean"),
                                };
                                match (t_res, reg_res, deb_res) {
                                    (Ok(t), Ok(reg), Ok(deb)) => {
                                        recipe.edits.push(EditOp::PrunePlane {
                                            lineage: "0".into(), t, plane_normal: [0.0, 1.0, 0.0], spawn_regrowth: reg, emit_debris: deb,
                                        });
                                        (serde_json::json!({ "ok": true, "edit_count": recipe.edits.len(), "kind": kind }), false)
                                    }
                                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                                        (serde_json::json!({ "ok": false, "code": -32602, "error": e }), true)
                                    }
                                }
                            }
                            "guide_spline" => {
                                let role = args.get("target_role").and_then(|v| v.as_str()).unwrap_or("bough").to_string();
                                let strength = match args.get("strength") {
                                    None => Ok(0.5f32),
                                    Some(v) => v.as_f64().map(|x| (x as f32).clamp(0.0, 1.0)).ok_or("strength must be a number"),
                                };
                                let pts_res: Result<Vec<[f32; 3]>, &str> = match args.get("points") {
                                    None => Ok(vec![[0.0, 2.0, 0.0], [2.0, 5.0, 0.0]]),
                                    Some(v) => v.as_array().ok_or("points must be an array of [x,y,z]").and_then(|arr| {
                                        if arr.len() < 2 { return Err("guide_spline points must contain at least 2 points"); }
                                        let mut out = Vec::with_capacity(arr.len());
                                        for item in arr {
                                            let a = item.as_array().ok_or("each point must be [x,y,z]")?;
                                            if a.len() != 3 { return Err("each point must have 3 coordinates"); }
                                            out.push([
                                                a[0].as_f64().ok_or("coord must be a number")? as f32,
                                                a[1].as_f64().ok_or("coord must be a number")? as f32,
                                                a[2].as_f64().ok_or("coord must be a number")? as f32,
                                            ]);
                                        }
                                        Ok(out)
                                    }),
                                };
                                match (strength, pts_res) {
                                    (Ok(strength), Ok(points)) => {
                                        recipe.edits.push(EditOp::GuideSpline { target_role: role.clone(), points, strength });
                                        (serde_json::json!({ "ok": true, "edit_count": recipe.edits.len(), "kind": kind, "target_role": role }), false)
                                    }
                                    (Err(e), _) | (_, Err(e)) => (serde_json::json!({ "ok": false, "code": -32602, "error": e }), true),
                                }
                            }
                            other => (serde_json::json!({ "ok": false, "code": -32602, "error": format!("invalid edit kind '{other}'") }), true),
                        }
                    }
                    "list_edits" => {
                        let items: Vec<serde_json::Value> = recipe
                            .edits
                            .iter()
                            .enumerate()
                            .map(|(i, e)| {
                                let op_json = serde_json::to_value(e)
                                    .unwrap_or_else(|_| serde_json::Value::String(format!("{e:?}")));
                                serde_json::json!({ "index": i, "op": op_json })
                            })
                            .collect();
                        (serde_json::json!({ "ok": true, "count": items.len(), "edits": items }), false)
                    }
                    "remove_edit" => {
                        match args.get("index").and_then(|v| v.as_u64()) {
                            Some(idx) if (idx as usize) < recipe.edits.len() => {
                                recipe.edits.remove(idx as usize);
                                (serde_json::json!({ "ok": true, "removed": idx, "edit_count": recipe.edits.len() }), false)
                            }
                            Some(idx) => (serde_json::json!({ "ok": false, "code": -32602, "error": format!("edit index {idx} out of range (len={})", recipe.edits.len()) }), true),
                            None => (serde_json::json!({ "ok": false, "code": -32602, "error": "missing integer index" }), true),
                        }
                    }
                    "export_usd" => {
                        let default_out = format!("out/{}", recipe.id);
                        let out_dir = args.get("out").and_then(|v| v.as_str()).unwrap_or(&default_out);
                        let tex_res = match args.get("tex_res") {
                            None => Ok(4096u32),
                            Some(v) => match v.as_u64() {
                                Some(x) if (128..=8192).contains(&x) && x.is_power_of_two() => Ok(x as u32),
                                Some(x) => Err(format!("tex_res must be power-of-two in 128..=8192 (got {x})")),
                                None => Err("tex_res must be a positive integer".to_string()),
                            },
                        };
                        let usdz_res = match args.get("usdz") {
                            None => Ok(false),
                            Some(v) => v.as_bool().ok_or_else(|| "usdz must be a boolean".to_string()),
                        };
                        let target_res = match args.get("target").and_then(|v| v.as_str()) {
                            None => Ok(recipe.target),
                            Some("standard") | Some("nanite") => Ok(TargetProfile::Nanite),
                            Some("lod") => Ok(TargetProfile::Lod),
                            Some("ue5.7") => Ok(TargetProfile::Ue57),
                            Some(other) => Err(format!("invalid target '{other}'")),
                        };
                        match (tex_res, usdz_res, target_res) {
                            (Err(e), _, _) | (_, Err(e), _) => (serde_json::json!({ "ok": false, "code": -32602, "error": e }), true),
                            (_, _, Err(msg)) => (serde_json::json!({ "ok": false, "code": -32602, "error": msg }), true),
                            (Ok(tex_res), Ok(write_usdz), Ok(target)) => {
                                let no_imp = args.get("no_impostor").and_then(|v| v.as_bool()).unwrap_or(false);
                                let force_imp = args.get("force_impostor").and_then(|v| v.as_bool()).unwrap_or(false);
                                let sync_marker = args.get("write_sync_marker").and_then(|v| v.as_bool()).unwrap_or(false);
                                if no_imp && force_imp {
                                    (serde_json::json!({ "ok": false, "code": -32602, "error": "no_impostor and force_impostor are mutually exclusive" }), true)
                                } else {
                                let g = grow_plant(&recipe, recipe.default_seed, recipe.age, recipe.season);
                                let asset = mesh_plant(g, &recipe, recipe.season, MeshOptions::hero_with_tex(tex_res), 0.0);
                                let inc_imp = if no_imp {
                                    false
                                } else if force_imp {
                                    true
                                } else {
                                    sylva_core::impostor_recommended(&recipe, asset.drawn_height())
                                };
                                match export_asset_with_options(&asset, &recipe, &PathBuf::from(out_dir), ExportOptions { target, write_usdz, include_impostor: inc_imp, ue_external_refs: false }) {
                                    Ok(rep) => {
                                        let mut marker_err: Option<String> = None;
                                        if sync_marker {
                                            let out_pb = PathBuf::from(out_dir);
                                            let parent = match out_pb.parent() {
                                                Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
                                                _ => PathBuf::from("."),
                                            };
                                            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
                                            if let Err(e) = std::fs::write(parent.join(".usdview_reload"), format!("{stamp}\n")) {
                                                marker_err = Some(e.to_string());
                                            }
                                        }
                                        let chk = run_usdchecker_check(&rep.root_usda, rep.usdz_path.as_deref());
                                        let chk_missing = chk.contains("not found");
                                        let chk_failed = chk.starts_with("FAIL") || chk.starts_with("ERR") || marker_err.is_some();
                                        (serde_json::json!({ "ok": !chk_failed, "export_ok": true, "root_usda": rep.root_usda.display().to_string(), "target": target.as_str(), "bytes": rep.bytes_total, "impostor_included": inc_imp, "usdchecker": chk, "usdchecker_missing": chk_missing, "sync_marker_error": marker_err }), chk_failed)
                                    }
                                    Err(e) => (serde_json::json!({ "ok": false, "error": e.to_string() }), true),
                                }
                                }
                            }
                        }
                    }
                    other => (serde_json::json!({ "ok": false, "error": format!("unknown tool '{other}'") }), true),
                };
                serde_json::json!({
                    "content": [{ "type": "text", "text": payload.to_string() }],
                    "isError": is_err
                })
            }
            "ping" => serde_json::json!({}),
            other => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Method not found: {other}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };

        let resp = serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result });
        writeln!(out, "{resp}")?;
        out.flush()?;
    }
    Ok(())
}

struct LiveApp {
    state: StudioState,
    renderer: SylvaRenderer,
    gpu_asset: GpuAsset,
    lab_gpu: GpuAsset,
    lab_cam: Camera,
    vp_target: ViewportTarget,
    lab_target: ViewportTarget,
    vp_tex_id: egui::TextureId,
    lab_tex_id: egui::TextureId,
    last_lab_idx: usize,
    tx_req: Sender<BuildRequest>,
    rx_res: Receiver<BuildResult>,
    tx_exp: Sender<ExportRequest>,
    rx_exp: Receiver<Result<(String, String), String>>,
    rx_chk: Option<Receiver<String>>,
    start_time: Instant,
}

impl eframe::App for LiveApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        while let Ok(res) = self.rx_res.try_recv() {
            if res.rev > self.state.last_applied_rev {
                self.state.last_applied_rev = res.rev;
                if let Some(asset) = res.asset {
                    self.gpu_asset = self.renderer.upload_asset(&asset);
                    let (lg, lc) = build_lab_gpu_asset(&self.renderer, &asset, self.state.proto_lab_idx);
                    self.lab_gpu = lg;
                    self.lab_cam = lc;
                    self.state.last_asset = asset;
                    self.state.current_draft = res.draft;
                    if res.auto_frame {
                        self.state.frame_camera();
                    }
                    self.state.status_msg = format!(
                        "Updated {} ({:.1} ms)",
                        if res.draft { "draft" } else { "hero" },
                        self.state.last_asset.timings.total
                    );
                }
                if let Some((seeds, stats, thumbs)) = res.carousel {
                    self.state.carousel_seeds = seeds;
                    self.state.carousel_stats = stats;
                    self.state.carousel_thumbs = thumbs;
                    self.state.carousel_dirty = false;
                }
                if res.rev >= self.state.rev {
                    self.state.pending_build = false;
                }
            }
        }
        if let Some(ref rx) = self.rx_chk
            && let Ok(msg) = rx.try_recv() {
                if msg.starts_with("PASS") {
                    self.state.last_checked_sig = Some(self.state.export_sig());
                }
                self.state.usdchecker_log = msg;
                self.rx_chk = None;
            }
        while let Ok(exp) = self.rx_exp.try_recv() {
            self.state.pending_export = false;
            match exp {
                Ok((path, chk)) => {
                    let short_chk = if chk.starts_with("PASS") {
                        self.state.last_checked_sig = Some(self.state.export_sig());
                        "PASS"
                    } else if chk.starts_with("FAIL") {
                        "FAIL"
                    } else {
                        &chk
                    };
                    if short_chk == "FAIL" {
                        self.state.show_bottom_drawer = true;
                        self.state.drawer_tab = DrawerTab::UsdExport;
                    }
                    self.state.status_msg = format!("Exported {path} (usdchecker: {short_chk})");
                    self.state.usdchecker_log = chk;
                }
                Err(e) => {
                    self.state.show_bottom_drawer = true;
                    self.state.drawer_tab = DrawerTab::UsdExport;
                    self.state.usdchecker_log = format!("FAIL: {e}");
                    self.state.status_msg = format!("Export error: {e}");
                }
            }
        }

        // HiDPI-aware dynamic viewport resizing driven by actual CentralPanel size!
        let ppp = ui.ctx().pixels_per_point().max(1.0);
        let want_w = (self.state.last_vp_size.x.max(320.0) * ppp) as u32;
        let want_h = (self.state.last_vp_size.y.max(240.0) * ppp) as u32;
        if (want_w as i32 - self.vp_target.width as i32).abs() > 16
            || (want_h as i32 - self.vp_target.height as i32).abs() > 16
        {
            self.vp_target = self.renderer.create_target(want_w, want_h);
            if let Some(wgpu_rs) = frame.wgpu_render_state() {
                wgpu_rs.renderer.write().update_egui_texture_from_wgpu_texture(
                    &self.renderer.device,
                    &self.vp_target.color_view,
                    wgpu::FilterMode::Linear,
                    self.vp_tex_id,
                );
            }
        }
        if self.last_lab_idx != self.state.proto_lab_idx {
            let (lg, lc) = build_lab_gpu_asset(&self.renderer, &self.state.last_asset, self.state.proto_lab_idx);
            self.lab_gpu = lg;
            self.lab_cam = lc;
            self.last_lab_idx = self.state.proto_lab_idx;
        }

        let t = self.start_time.elapsed().as_secs_f32();
        self.renderer.render_to_target(&self.gpu_asset, &self.state.camera(), &self.vp_target, &self.state.scene_settings(t));
        if self.state.show_right_panel {
            let lw = (self.state.last_lab_size.x.max(180.0) * ppp) as u32;
            let lh = (self.state.last_lab_size.y.max(64.0) * ppp) as u32;
            if (lw as i32 - self.lab_target.width as i32).abs() > 16
                || (lh as i32 - self.lab_target.height as i32).abs() > 16
            {
                self.lab_target = self.renderer.create_target(lw, lh);
                if let Some(wgpu_rs) = frame.wgpu_render_state() {
                    wgpu_rs.renderer.write().update_egui_texture_from_wgpu_texture(
                        &self.renderer.device,
                        &self.lab_target.color_view,
                        wgpu::FilterMode::Linear,
                        self.lab_tex_id,
                    );
                }
            }
            let mut ls = self.state.scene_settings(t);
            ls.show_mannequin = false;
            ls.show_ground = false;
            ls.dark_backdrop = true;
            let lab_cam = self.state.apply_lab_orbit(&self.lab_cam);
            self.state.lab_cam_dist = (lab_cam.eye - lab_cam.target).length().max(0.05);
            self.state.lab_cam_fov_deg = lab_cam.fov_y_deg;
            self.renderer.render_to_target(&self.lab_gpu, &lab_cam, &self.lab_target, &ls);
        }

        let act = draw_studio_ui(ui, &mut self.state, self.vp_tex_id, Some(self.lab_tex_id));
        let want_carousel = self.state.show_bottom_drawer
            && self.state.drawer_tab == DrawerTab::SeedCarousel
            && self.state.carousel_dirty
            && !self.state.pending_build
            && !self.state.current_draft;
        if act.changed_draft || act.changed_hero || want_carousel {
            self.state.rev += 1;
            let carousel_only = want_carousel && !act.changed_draft && !act.changed_hero;
            if !carousel_only {
                self.state.pending_build = true;
            }
            if self.tx_req.send(BuildRequest {
                rev: self.state.rev,
                recipe: self.state.recipe.clone(),
                seed: self.state.seed,
                age: self.state.age,
                season: self.state.season,
                density: self.state.canopy_density,
                style: self.state.style,
                draft: act.changed_draft && !act.changed_hero,
                auto_frame: act.auto_frame,
                compute_carousel: !act.changed_draft
                    && self.state.show_bottom_drawer
                    && self.state.drawer_tab == DrawerTab::SeedCarousel
                    && self.state.carousel_dirty,
                carousel_only,
                carousel_seeds: self.state.carousel_seeds,
            }).is_err() {
                self.state.pending_build = false;
                self.state.status_msg = "ERR: build worker stopped".into();
            }
        }
        if act.run_usdchecker && self.rx_chk.is_none() {
            let out_root = if self.state.export_dir.trim().is_empty() { "out" } else { self.state.export_dir.trim() };
            let rp = std::path::PathBuf::from(out_root).join(&self.state.recipe.id).join(format!("{}.usda", self.state.recipe.id));
            if rp.exists() {
                self.state.usdchecker_log = "Running usdchecker asynchronously...".into();
                let (tx_chk, rx_chk) = std::sync::mpsc::channel::<String>();
                std::thread::spawn(move || {
                    let up = rp.with_extension("usdz");
                    let res = run_usdchecker_check(&rp, if up.exists() { Some(&up) } else { None });
                    let _ = tx_chk.send(res);
                });
                self.rx_chk = Some(rx_chk);
            } else {
                self.state.usdchecker_log = format!("ERR: {} not found — export first", rp.display());
            }
        }
        if (act.export_clicked || act.sync_usdview) && !self.state.pending_export {
            self.state.pending_export = true;
            self.state.export_seq += 1;
            let res_lbl = if self.state.export_tex_res >= 1024 {
                format!("{}K", self.state.export_tex_res / 1024)
            } else {
                format!("{}px", self.state.export_tex_res)
            };
            self.state.status_msg = format!("Exporting {res_lbl} USD package...");
            let out_root = if self.state.export_dir.trim().is_empty() { "out".to_string() } else { self.state.export_dir.trim().to_string() };
            if self.tx_exp.send(ExportRequest {
                asset: self.state.last_asset.clone(),
                recipe: self.state.recipe.clone(),
                seed: self.state.seed,
                age: self.state.age,
                season: self.state.season,
                density: self.state.canopy_density,
                style: self.state.style,
                is_draft: self.state.current_draft || self.state.pending_build,
                out_dir: PathBuf::from(&out_root).join(&self.state.recipe.id),
                target: self.state.target,
                write_usdz: self.state.write_usdz,
                include_impostor: self.state.include_impostor,
                tex_res: self.state.export_tex_res,
                write_sync_marker: act.sync_usdview,
                rev: self.state.export_seq,
            }).is_err() {
                self.state.pending_export = false;
                self.state.status_msg = "ERR: export worker stopped".into();
            }
        }
        if self.state.wind_preset != WindPreset::Calm || self.state.pending_build || self.state.pending_export || self.rx_chk.is_some() {
            ui.ctx().request_repaint();
        }
    }
}

fn run_usdchecker_check(root_usda: &std::path::Path, usdz_path: Option<&std::path::Path>) -> String {
    let checker_bin = ["usdchecker", "/usr/bin/usdchecker", "/opt/homebrew/bin/usdchecker"]
        .into_iter()
        .find(|bin| {
            std::path::Path::new(bin).exists()
                || std::process::Command::new(bin)
                    .arg("--version")
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok()
        });
    let Some(checker_bin) = checker_bin else {
        return "usdchecker not found on PATH or /usr/bin".to_string();
    };
    let mut targets = vec![root_usda];
    if let Some(u) = usdz_path {
        targets.push(u);
    }
    let mut fails = Vec::new();
    for tf in &targets {
        match std::process::Command::new(checker_bin).arg(tf).output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                let out = String::from_utf8_lossy(&o.stdout);
                fails.push(format!("{}: {}\n{}", tf.display(), err.trim(), out.trim()));
            }
            Err(e) => return format!("ERR: {e}"),
        }
    }
    if fails.is_empty() {
        format!("PASS (0 errors, {} checked)", targets.len())
    } else {
        format!("FAIL:\n{}", fails.join("\n---\n"))
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    sylva_render::use_gpu();
    let recipe = match &args.recipe {
        Some(p) => load_from_path_or_id(&p.to_string_lossy())?,
        None => load_builtin(&args.species)?,
    };
    if args.mcp {
        return run_mcp_server(recipe);
    }
    if let Some(snap) = &args.snapshot {
        return run_snapshot(recipe, args.mode.as_str(), &args, snap);
    }

    let mut state = StudioState::new(recipe, args.mode.as_str());
    state.recipe_path = args.recipe.clone();
    state.start_with(&args)?;
    let (tx_req, rx_req) = channel::<BuildRequest>();
    let (tx_res, rx_res) = channel::<BuildResult>();
    let (tx_exp, rx_exp) = channel::<ExportRequest>();
    let (tx_exp_res, rx_exp_res) = channel::<Result<(String, String), String>>();

    std::thread::spawn(move || {
        while let Ok(mut req) = rx_req.recv() {
            while let Ok(newer) = rx_req.try_recv() {
                let keep_any_mesh = !req.carousel_only || !newer.carousel_only;
                let keep_auto = req.auto_frame;
                let keep_car = req.compute_carousel;
                let next_draft = if newer.carousel_only {
                    req.draft
                } else {
                    newer.draft
                };
                req = newer;
                req.carousel_only = !keep_any_mesh;
                req.draft = next_draft;
                req.auto_frame |= keep_auto;
                req.compute_carousel |= keep_car;
            }
            let asset = if req.carousel_only {
                None
            } else {
                Some(generate_sync(&req.recipe, req.seed, req.age, req.season, req.density, req.style, req.draft))
            };
            let carousel = if req.compute_carousel && (!req.draft || req.carousel_only) {
                let seeds = req.carousel_seeds;
                let mut stats = [(0usize, 0.0f32); 6];
                let mut thumbs = vec![SeedThumb::default(); 6];
                for i in 0..6 {
                    if let (true, Some(a)) = (seeds[i] == req.seed, &asset) {
                        stats[i] = (a.organs().len(), a.graph.height());
                        thumbs[i] = build_seed_thumb(&a.graph);
                    } else {
                        let g = grow_plant(&req.recipe.individual(seeds[i]), seeds[i], req.age, req.season);
                        stats[i] = (g.organs.len(), g.height());
                        thumbs[i] = build_seed_thumb(&g);
                    }
                }
                Some((seeds, stats, thumbs))
            } else {
                None
            };
            let _ = tx_res.send(BuildResult {
                rev: req.rev,
                draft: req.draft,
                auto_frame: req.auto_frame,
                asset,
                carousel,
            });
        }
    });
    std::thread::spawn(move || {
        while let Ok(req) = rx_exp.recv() {
            // Never silently export a Draft mesh (0 LODs!) — automatically rebuild Hero first!
            let mut asset = if req.is_draft {
                generate_sync(&req.recipe, req.seed, req.age, req.season, req.density, req.style, false)
            } else {
                req.asset
            };
            if asset.textures.bark_albedo.width != req.tex_res {
                asset.textures = sylva_mesh::textures::bake_textures(&req.recipe, asset.season, asset.seed, req.tex_res);
            }
            let msg = export_asset_with_options(
                &asset,
                &req.recipe,
                &req.out_dir,
                ExportOptions { target: req.target, write_usdz: req.write_usdz, include_impostor: req.include_impostor, ue_external_refs: false },
            )
            .and_then(|rep| {
                if req.write_sync_marker {
                    let sync_dir = req
                        .out_dir
                        .parent()
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(|| req.out_dir.clone());
                    std::fs::create_dir_all(&sync_dir)?;
                    let unix_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or(0);
                    let nonce = format!("{unix_ms}-{}", req.rev);
                    std::fs::write(sync_dir.join(".usdview_reload"), nonce)?;
                }
                let chk = run_usdchecker_check(&rep.root_usda, rep.usdz_path.as_deref());
                Ok((rep.root_usda.display().to_string(), chk))
            })
            .map_err(|e| e.to_string());
            let _ = tx_exp_res.send(msg);
        }
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 860.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Sylva Studio",
        options,
        Box::new(move |cc| {
            let wgpu_rs = cc.wgpu_render_state.as_ref().expect("wgpu render state");
            let renderer = SylvaRenderer::from_device_queue(
                wgpu_rs.device.clone(),
                wgpu_rs.queue.clone(),
                wgpu::TextureFormat::Rgba8Unorm,
            )
            .expect("SylvaRenderer");
            let gpu_asset = renderer.upload_asset(&state.last_asset);
            let (lab_gpu, lab_cam) = build_lab_gpu_asset(&renderer, &state.last_asset, 0);
    state.lab_cam_dist = (lab_cam.eye - lab_cam.target).length().max(0.05);
    state.lab_cam_fov_deg = lab_cam.fov_y_deg;
            let vp_target = renderer.create_target(1150, 780);
            // Match Leaf / Prototype Lab target aspect ratio EXACTLY to draw_studio_ui() (zero stretch!)
    let est_panel_w = 295.0f32 - 22.0;
    let est_lab_h = lab_viewport_height(est_panel_w, state.show_bottom_drawer);
    let lab_target = renderer.create_target(
        (est_panel_w * 2.0).round().max(128.0) as u32,
        (est_lab_h * 2.0).round().max(64.0) as u32,
    );
            let vp_tex_id = wgpu_rs.renderer.write().register_native_texture(&renderer.device, &vp_target.color_view, wgpu::FilterMode::Linear);
            let lab_tex_id = wgpu_rs.renderer.write().register_native_texture(&renderer.device, &lab_target.color_view, wgpu::FilterMode::Linear);
            Ok(Box::new(LiveApp {
                state,
                renderer,
                gpu_asset,
                lab_gpu,
                lab_cam,
                vp_target,
                lab_target,
                vp_tex_id,
                lab_tex_id,
                last_lab_idx: 0,
                tx_req,
                rx_res,
                tx_exp,
                rx_exp: rx_exp_res,
                rx_chk: None,
                start_time: Instant::now(),
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}
