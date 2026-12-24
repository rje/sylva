//! A reference photo beside the plant. Only photos that are on this disk already; nothing is fetched.

use std::path::{Path, PathBuf};

pub const WIDTH: f32 = 360.0;
/// Larger photos are made smaller to fit in the graphics card's textures.
const LARGEST: u32 = 1600;

#[derive(Default)]
pub struct Photo {
    pub show: bool,
    /// Given at the start; otherwise the folder that `sylva verify --setup` fills.
    pub folder: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    at: usize,
    species: String,
    loaded: Option<(PathBuf, Result<egui::TextureHandle, String>)>,
}

impl Photo {
    pub fn look_for(&mut self, species: &str) {
        if self.species == species {
            return;
        }
        self.species = species.to_string();
        let folder = self.folder.clone().unwrap_or_else(|| Path::new("target/inputs/photos").join(species));
        let is_photo = |p: &PathBuf| p.extension().is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|k| e.eq_ignore_ascii_case(k)));
        self.files = std::fs::read_dir(folder).map(|d| d.filter_map(|e| Some(e.ok()?.path())).filter(is_photo).collect()).unwrap_or_default();
        // Pictures of the whole plant first.
        self.files.sort_by_key(|p| (!p.to_string_lossy().contains("whole"), p.clone()));
        self.at = 0;
        self.show &= !self.files.is_empty();
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<&Result<egui::TextureHandle, String>> {
        let file = self.files.get(self.at)?;
        if self.loaded.as_ref().is_none_or(|(f, _)| f != file) {
            let read = image::ImageReader::open(file).map_err(|e| e.to_string()).and_then(|r| r.with_guessed_format().map_err(|e| e.to_string()));
            let made = read.and_then(|r| r.decode().map_err(|e| e.to_string())).map(|img| {
                let img = if img.width().max(img.height()) > LARGEST { img.thumbnail(LARGEST, LARGEST) } else { img }.to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                ctx.load_texture("photo", egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR)
            });
            self.loaded = Some((file.clone(), made));
        }
        self.loaded.as_ref().map(|l| &l.1)
    }
}

pub fn panel(root: &mut egui::Ui, photo: &mut Photo) {
    if !photo.show {
        return;
    }
    egui::Panel::right("photo").default_size(WIDTH).resizable(true).show(root, |ui| {
        let n = photo.files.len();
        ui.horizontal(|ui| {
            if ui.small_button("<").clicked() {
                photo.at = (photo.at + n - 1) % n;
            }
            if ui.small_button(">").clicked() {
                photo.at = (photo.at + 1) % n;
            }
            let name = photo.files[photo.at].file_name().unwrap_or_default().to_string_lossy();
            ui.label(egui::RichText::new(format!("{} of {n}  {name}", photo.at + 1)).small());
        });
        let ctx = ui.ctx().clone();
        match photo.texture(&ctx) {
            Some(Ok(t)) => {
                ui.add(egui::Image::new(t).shrink_to_fit());
            }
            Some(Err(e)) => {
                ui.label(format!("This photo cannot be read: {e}"));
            }
            None => {}
        }
    });
}
