//! The recipe's node graph: a canvas of cards and wires, and the inputs of the chosen card.

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::collections::BTreeMap;
use sylva_core::form_nodes::{NodeGraph, NodeInput, OPS, VALUES, bare, inputs_of, op_of};
use sylva_core::form_view::{Card, HEAD, ROW, WIDE, about, cards, inside, inside_mut, show, typed};
use sylva_core::{Season, SpeciesRecipe};

const THING: Color32 = Color32::from_rgb(116, 164, 236);
const VALUE: Color32 = Color32::from_rgb(236, 158, 84);
const GROUP: Color32 = Color32::from_rgb(132, 214, 146);
const INK: Color32 = Color32::from_rgb(232, 238, 236);
const DIM: Color32 = Color32::from_rgb(158, 172, 176);
const WRONG: Color32 = Color32::from_rgb(245, 96, 86);

#[derive(Default)]
pub struct GraphView {
    /// The groups that are open, from the outside in.
    path: Vec<String>,
    chosen: Option<String>,
    /// Text that is being typed, by input.
    typing: BTreeMap<String, String>,
    error: String,
    new_name: String,
    new_op: String,
    /// Whether the view was moved by hand; until then the graph fills the canvas.
    seen: bool,
    zoom: f32,
    pan: Vec2,
    /// Where the canvas begins on the screen.
    corner: Pos2,
    /// Cards that were moved by hand, and where to.
    moved: BTreeMap<String, Vec2>,
    held: Held,
    /// The species that is shown.
    of: String,
}

#[derive(Default, Clone, PartialEq)]
enum Held {
    #[default]
    Nothing,
    Canvas,
    Card(String),
    Wire(String),
}

fn colour(c: &Card) -> Color32 {
    if c.op == "group" { GROUP } else if c.value { VALUE } else { THING }
}

/// As much of a text as fits.
fn cut(text: &str, letters: usize) -> String {
    if text.chars().count() <= letters { text.into() } else { text.chars().take(letters.saturating_sub(1)).chain(['…']).collect() }
}

impl GraphView {
    fn open(&mut self, path: Vec<String>) {
        (self.path, self.chosen, self.seen) = (path, None, false);
        self.typing.clear();
        self.moved.clear();
    }

    /// Starts over when another species is loaded or an open group is gone.
    fn keep_up(&mut self, recipe: &SpeciesRecipe) {
        if self.of != recipe.display_name || recipe.nodes.as_ref().is_none_or(|g| inside(g, &self.path).is_none()) {
            self.open(vec![]);
            self.error.clear();
            self.of = recipe.display_name.clone();
        }
    }

    /// The recipe with a change to the graph that is shown, if it can still be built.
    fn changed(&mut self, recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season, change: impl FnOnce(&mut NodeGraph)) -> Option<SpeciesRecipe> {
        let mut next = recipe.clone();
        change(inside_mut(next.nodes.as_mut()?, &self.path)?);
        let read = next.to_toml().map_err(|e| e.to_string()).and_then(|t| SpeciesRecipe::from_toml(&t).map_err(|e| e.to_string()));
        match read.and_then(|r| sylva_mesh::graph_problem(&r.individual(seed), seed, age, season).map_or(Ok(r), Err)) {
            Ok(r) => {
                self.error.clear();
                self.typing.clear();
                Some(r)
            }
            Err(e) => {
                self.error = e;
                None
            }
        }
    }

    /// The canvas. Returns the recipe if a wire changed it.
    pub fn canvas(&mut self, ui: &mut egui::Ui, recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season) -> Option<SpeciesRecipe> {
        self.keep_up(recipe);
        let graph = recipe.nodes.as_ref()?;
        ui.horizontal(|ui| {
            for k in 0..=self.path.len() {
                let name = if k == 0 { recipe.display_name.as_str() } else { self.path[k - 1].as_str() };
                if k > 0 {
                    ui.label(RichText::new("›").color(DIM));
                }
                if ui.selectable_label(k == self.path.len(), name).clicked() && k < self.path.len() {
                    let path = self.path[..k].to_vec();
                    self.open(path);
                }
            }
            if ui.small_button("Fit").clicked() {
                self.seen = false;
                self.moved.clear();
            }
            ui.label(RichText::new("Drag from a dot to an input to wire. Double-click a green group to open it.").small().color(DIM));
        });
        let mut all = cards(inside(graph, &self.path)?);
        for c in &mut all {
            if let Some(m) = self.moved.get(&c.name) {
                c.at = [c.at[0] + m.x, c.at[1] + m.y];
            }
        }
        let (area, hand) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.corner = area.min;
        if !self.seen {
            let far = all.iter().fold(Vec2::ZERO, |m, c| m.max(Vec2::new(c.at[0] + WIDE, c.at[1] + c.tall())));
            self.zoom = ((area.width() - 24.0) / far.x).min((area.height() - 24.0) / far.y).clamp(0.12, 1.15);
            self.pan = (area.size() - far * self.zoom) * 0.5;
        }
        if let Some(at) = hand.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            let more = pinch * (wheel * 0.003).exp();
            let next = (self.zoom * more).clamp(0.1, 3.0);
            self.seen |= next != self.zoom;
            let from = at - area.min;
            self.pan = from - (from - self.pan) * (next / self.zoom);
            self.zoom = next;
        }
        let (zoom, origin) = (self.zoom, area.min + self.pan);
        let on = |p: [f32; 2]| origin + Vec2::from(p) * zoom;
        let body = |c: &Card| Rect::from_min_size(on(c.at), Vec2::new(WIDE, c.tall()) * zoom);
        let under = |p: Pos2| all.iter().rev().find(|c| body(c).contains(p));
        let outlet = |p: Pos2| all.iter().find(|c| on(c.outlet()).distance(p) < (9.0 * zoom).max(7.0));

        // --- hand
        let mut next = None;
        let at = hand.interact_pointer_pos();
        if hand.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.seen = true;
            self.held = outlet(p).map(|c| Held::Wire(c.name.clone())).or_else(|| under(p).map(|c| Held::Card(c.name.clone()))).unwrap_or(Held::Canvas);
        }
        match self.held.clone() {
            Held::Canvas => (self.pan, self.seen) = (self.pan + hand.drag_delta(), true),
            Held::Card(name) => *self.moved.entry(name).or_default() += hand.drag_delta() / zoom,
            _ => {}
        }
        if hand.drag_stopped() {
            if let (Held::Wire(name), Some(p)) = (self.held.clone(), at)
                && let Some(to) = under(p).filter(|c| c.name != name)
            {
                let row = ((p.y - on(to.at).y) / zoom - HEAD) / ROW;
                match to.ports.get(row.max(0.0) as usize).filter(|_| row >= 0.0 && inputs_of(&to.op).is_some()) {
                    Some(port) => {
                        let (block, input, op) = (to.name.clone(), port.name.clone(), to.op.clone());
                        next = self.changed(recipe, seed, age, season, |g| wire(g, &name, &block, &input, &op));
                    }
                    None => self.error = "Let go of the wire over one of a block's inputs.".into(),
                }
            }
            self.held = Held::Nothing;
        }
        if hand.clicked() {
            self.chosen = at.and_then(under).map(|c| c.name.clone());
            self.typing.clear();
        }
        if hand.double_clicked()
            && let Some(c) = at.and_then(under).filter(|c| c.op == "group")
        {
            let path = self.path.iter().cloned().chain([c.name.clone()]).collect();
            self.open(path);
        }

        // --- picture
        let paint = ui.painter_at(area);
        paint.rect_filled(area, 3.0, Color32::from_rgb(22, 26, 30));
        let by: BTreeMap<&str, &Card> = all.iter().map(|c| (c.name.as_str(), c)).collect();
        let bow = |a: Pos2, b: Pos2, stroke: Stroke| {
            let d = Vec2::X * ((b.x - a.x).abs() * 0.5).max(20.0 * zoom);
            paint.add(egui::epaint::CubicBezierShape::from_points_stroke([a, a + d, b - d, b], false, Color32::TRANSPARENT, stroke));
        };
        for c in &all {
            for (k, port) in c.ports.iter().enumerate() {
                for from in port.from.iter().filter_map(|n| by.get(n.as_str())) {
                    let lit = self.chosen.as_ref().is_none_or(|n| *n == c.name || *n == from.name);
                    let col = if lit { colour(from) } else { colour(from).gamma_multiply(0.22) };
                    bow(on(from.outlet()), on(c.inlet(k)), Stroke::new((if lit { 1.8 } else { 1.2 }) * zoom.max(0.5), col));
                }
            }
        }
        for c in &all {
            let (r, col) = (body(c), colour(c));
            let chosen = self.chosen.as_deref() == Some(&c.name);
            paint.rect_filled(r, 4.0 * zoom, Color32::from_rgb(38, 45, 51));
            paint.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), 3.0 * zoom)), 0.0, col);
            paint.rect_stroke(r, 4.0 * zoom, Stroke::new(if chosen { 2.5 } else { 1.0 }, if chosen { INK } else { col.gamma_multiply(0.7) }), StrokeKind::Inside);
            // Small letters nobody can read only cost time.
            if zoom > 0.22 {
                let head = paint.text(on([c.at[0] + 10.0, c.at[1] + 6.0]), Align2::LEFT_TOP, cut(&c.name, 15), FontId::proportional(13.5 * zoom), INK);
                paint.text(Pos2::new(head.right() + 7.0 * zoom, head.bottom() - 1.5 * zoom), Align2::LEFT_BOTTOM, &c.op, FontId::proportional(10.5 * zoom), col);
                for (k, port) in c.ports.iter().enumerate() {
                    let [x, y] = c.inlet(k);
                    let name = paint.text(on([x + 10.0, y]), Align2::LEFT_CENTER, &port.name, FontId::proportional(11.0 * zoom), DIM);
                    let room = (r.right() - name.right()) / zoom - 14.0;
                    paint.text(Pos2::new(name.right() + if port.name.is_empty() { 0.0 } else { 6.0 * zoom }, name.center().y), Align2::LEFT_CENTER, cut(&port.text, (room / 5.4) as usize), FontId::proportional(11.0 * zoom), INK);
                }
            }
            for (k, port) in c.ports.iter().enumerate().filter(|p| !p.1.from.is_empty()) {
                paint.circle_filled(on(c.inlet(k)), 3.2 * zoom, by.get(port.from[0].as_str()).map_or(DIM, |f| colour(f)));
            }
            paint.circle_filled(on(c.outlet()), 4.2 * zoom, col);
        }
        if let (Held::Wire(name), Some(p)) = (&self.held, at)
            && let Some(c) = by.get(name.as_str())
        {
            bow(on(c.outlet()), p, Stroke::new(2.0, INK));
        }
        next
    }

    /// The chosen card's inputs, and a way to add and remove cards.
    pub fn inputs(&mut self, ui: &mut egui::Ui, recipe: &SpeciesRecipe, seed: u64, age: f32, season: Season) -> Option<SpeciesRecipe> {
        self.keep_up(recipe);
        let group = inside(recipe.nodes.as_ref()?, &self.path)?;
        let mut next = None;
        if !self.error.is_empty() {
            ui.label(RichText::new(&self.error).small().color(WRONG));
        }
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("new_op").selected_text(if self.new_op.is_empty() { "Add a node" } else { &self.new_op }).width(104.0).show_ui(ui, |ui| {
                for (op, _) in VALUES.iter().chain(&OPS) {
                    ui.selectable_value(&mut self.new_op, op.to_string(), *op).on_hover_text(about(op));
                }
            });
            ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("its name").desired_width(80.0));
            let name = self.new_name.trim().to_string();
            let free = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !group.contains_key(&name);
            if ui.add_enabled(free && !self.new_op.is_empty(), egui::Button::new("Add")).clicked() {
                let op = NodeInput::Text(self.new_op.clone());
                next = self.changed(recipe, seed, age, season, |g| {
                    g.insert(name.clone(), NodeInput::Table(NodeGraph::from([("op".to_string(), op)])));
                });
                if next.is_some() {
                    self.chosen = Some(name);
                    self.new_name.clear();
                }
            }
        });
        ui.separator();
        let Some((name, node)) = self.chosen.clone().and_then(|n| group.get(&n).map(|g| (n, g))) else {
            ui.label(RichText::new("Choose a node in the graph to see its inputs.").color(DIM));
            return next;
        };
        let op = op_of(node).map(|o| o.0);
        let kind = op.unwrap_or(if matches!(node, NodeInput::Table(_)) { "group" } else { "formula" });
        ui.heading(RichText::new(&name).size(15.0));
        ui.label(RichText::new(format!("{kind}. {}", about(kind))).small().color(DIM));
        ui.add_space(4.0);
        let mut set: Option<(String, String)> = None;
        let mut line = |ui: &mut egui::Ui, typing: &mut BTreeMap<String, String>, input: &str, now: String| {
            let text = typing.entry(input.into()).or_insert_with(|| now.clone());
            let r = ui.add(egui::TextEdit::multiline(text).desired_rows(1).desired_width(f32::INFINITY).return_key(None));
            let done = r.lost_focus() || r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if done && *text != now {
                set = Some((input.into(), text.trim().into()));
            }
        };
        match (op, node) {
            (Some(op), NodeInput::Table(t)) => {
                for input in inputs_of(op).unwrap_or(&[]).iter().map(|i| bare(i)).chain(if VALUES.iter().any(|v| v.0 == op) { None } else { Some("when") }) {
                    let on = t.get(input);
                    ui.label(RichText::new(input).small().color(if on.is_some() { INK } else { DIM }));
                    line(ui, &mut self.typing, input, on.map_or(String::new(), show));
                }
            }
            (None, NodeInput::Table(_)) => {
                if ui.button("Open").clicked() {
                    let path = self.path.iter().cloned().chain([name.clone()]).collect();
                    self.open(path);
                    return next;
                }
            }
            _ => line(ui, &mut self.typing, "", show(node)),
        }
        if let Some((input, text)) = set {
            next = match typed(&text) {
                Ok(v) => self.changed(recipe, seed, age, season, |g| match g.get_mut(&name) {
                    Some(NodeInput::Table(t)) if text.is_empty() => { t.remove(&input); }
                    Some(NodeInput::Table(t)) => { t.insert(input, v); }
                    _ => { g.insert(name.clone(), v); }
                }),
                Err(e) => { self.error = e; None }
            };
        }
        ui.add_space(6.0);
        if ui.button("Delete this node").clicked() {
            next = self.changed(recipe, seed, age, season, |g| { g.remove(&name); });
            if next.is_some() {
                self.chosen = None;
            }
        }
        next
    }
}

/// Puts the block `name` into an input of another.
fn wire(g: &mut NodeGraph, name: &str, block: &str, input: &str, op: &str) {
    let Some(NodeInput::Table(t)) = g.get_mut(block) else { return };
    let thing = inputs_of(op).is_some_and(|l| l.iter().any(|i| i.strip_prefix('@') == Some(input)));
    let new = NodeInput::Text(if thing { format!("@{name}") } else { name.into() });
    match t.get_mut(input) {
        // What takes several gets one more.
        Some(NodeInput::List(l)) if thing => {
            if !l.contains(&new) {
                l.push(new);
            }
        }
        Some(old) if thing && input == "of" && *old != new => *old = NodeInput::List(vec![old.clone(), new]),
        _ => { t.insert(input.into(), new); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton};

    /// Draws the canvas once more, with these events.
    fn step(ctx: &egui::Context, view: &mut GraphView, recipe: &SpeciesRecipe, events: Vec<Event>) -> Option<SpeciesRecipe> {
        let mut out = None;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 700.0))), events, ..Default::default() };
        let mut drawn = ctx.run_ui(input, |ui| {
            if let Some(r) = view.canvas(ui, recipe, 5, 1.0, Season::Summer) {
                out = Some(r);
            }
        });
        drawn.textures_delta.clear();
        out
    }

    #[test]
    fn a_wire_drawn_by_hand_changes_the_recipe_and_a_wrong_one_does_not() {
        let recipe = sylva_species::load_builtin("sword_fern").unwrap();
        let (ctx, mut view) = (egui::Context::default(), GraphView::default());
        for _ in 0..3 {
            step(&ctx, &mut view, &recipe, vec![]);
        }
        let all = cards(recipe.nodes.as_ref().unwrap());
        let card = |n: &str| all.iter().find(|c| c.name == n).unwrap();
        let drag = |view: &mut GraphView, from: &str, to: &str, input: &str| {
            let on = |view: &GraphView, p: [f32; 2]| view.corner + view.pan + Vec2::from(p) * view.zoom;
            let port = card(to).ports.iter().position(|p| p.name == input).unwrap();
            let (a, b) = (on(view, card(from).outlet()), on(view, card(to).inlet(port)) + Vec2::X * 30.0 * view.zoom);
            let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            step(&ctx, view, &recipe, vec![Event::PointerMoved(a)]);
            step(&ctx, view, &recipe, vec![button(a, true)]);
            step(&ctx, view, &recipe, vec![Event::PointerMoved(a.lerp(b, 0.5))]);
            step(&ctx, view, &recipe, vec![Event::PointerMoved(b)]);
            step(&ctx, view, &recipe, vec![button(b, false)])
        };
        let next = drag(&mut view, "stubby", "coils", "size").expect("the wire was refused");
        let Some(NodeInput::Table(coils)) = next.nodes.as_ref().unwrap().get("coils") else { panic!() };
        assert_eq!(coils["size"], NodeInput::Text("stubby".into()));
        assert!(drag(&mut view, "stubby", "coils", "at").is_none());
        assert!(view.error.contains("stubby"), "{}", view.error);
    }

    #[test]
    fn a_change_that_cannot_be_built_is_named_and_refused() {
        let recipe = sylva_species::load_builtin("saguaro_cactus").unwrap();
        let mut view = GraphView { of: recipe.display_name.clone(), path: vec!["limb".into()], ..Default::default() };
        let set = |to: &str| {
            let to = to.to_string();
            move |g: &mut NodeGraph| {
                let Some(NodeInput::Table(t)) = g.get_mut("skin") else { panic!() };
                t.insert("radius".into(), NodeInput::Text(to));
            }
        };
        assert!(view.changed(&recipe, 5, 1.0, Season::Summer, set("girth * 0.8")).is_some());
        assert!(view.changed(&recipe, 5, 1.0, Season::Summer, set("grith * 0.8")).is_none());
        assert!(view.error.contains("did you mean `girth`"), "{}", view.error);
    }
}
