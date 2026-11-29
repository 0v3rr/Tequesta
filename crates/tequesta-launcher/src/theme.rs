use eframe::egui::{self, Color32, CornerRadius, Margin, Mesh, Pos2, Rect, Stroke, Vec2, Visuals};

pub const BG: Color32 = Color32::from_rgb(15, 14, 24);
pub const HEADER_BG: Color32 = Color32::from_rgb(24, 20, 36);
pub const BORDER: Color32 = Color32::from_rgb(82, 66, 108);
pub const ROW_HL: Color32 = Color32::from_rgb(44, 32, 62);
pub const WHITE: Color32 = Color32::from_rgb(246, 244, 250);
pub const MUTED: Color32 = Color32::from_rgb(172, 166, 194);
pub const CORAL: Color32 = Color32::from_rgb(255, 102, 140);
pub const AMBER: Color32 = Color32::from_rgb(255, 178, 84);
pub const TEAL: Color32 = Color32::from_rgb(72, 224, 212);
pub const RED: Color32 = Color32::from_rgb(245, 92, 96);

/// Applies the Vice palette and widget styling to the egui context.
pub fn apply_vice_style(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.extreme_bg_color = HEADER_BG;
    visuals.faint_bg_color = HEADER_BG;
    visuals.override_text_color = Some(WHITE);
    visuals.selection.bg_fill = ROW_HL;
    visuals.selection.stroke = Stroke::new(1.0_f32, CORAL);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = CornerRadius::same(4);

    let radius = CornerRadius::same(4);
    visuals.widgets.noninteractive.bg_fill = HEADER_BG;
    visuals.widgets.noninteractive.weak_bg_fill = HEADER_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, WHITE);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = HEADER_BG;
    visuals.widgets.inactive.weak_bg_fill = HEADER_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, WHITE);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = ROW_HL;
    visuals.widgets.hovered.weak_bg_fill = ROW_HL;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, CORAL);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, WHITE);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = ROW_HL;
    visuals.widgets.active.weak_bg_fill = ROW_HL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEAL);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEAL);
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = ROW_HL;
    visuals.widgets.open.weak_bg_fill = ROW_HL;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, CORAL);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, WHITE);
    visuals.widgets.open.corner_radius = radius;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    ctx.set_style(style);
}

/// Paints the 4 px Vice sunset gradient strip (CORAL -> AMBER -> TEAL).
pub fn draw_sunset_bar(ui: &mut egui::Ui) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), egui::Sense::hover());
    let mid_x = rect.center().x;

    let mut mesh = Mesh::default();
    let add_quad = |mesh: &mut Mesh, r: Rect, left_col: Color32, right_col: Color32| {
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(r.min.x, r.min.y), left_col);
        mesh.colored_vertex(Pos2::new(r.max.x, r.min.y), right_col);
        mesh.colored_vertex(Pos2::new(r.max.x, r.max.y), right_col);
        mesh.colored_vertex(Pos2::new(r.min.x, r.max.y), left_col);
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    };

    add_quad(
        &mut mesh,
        Rect::from_min_max(rect.min, Pos2::new(mid_x, rect.max.y)),
        CORAL,
        AMBER,
    );
    add_quad(
        &mut mesh,
        Rect::from_min_max(Pos2::new(mid_x, rect.min.y), rect.max),
        AMBER,
        TEAL,
    );
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Renders a framed card with Vice `HEADER_BG`, `BORDER`, and 10 px inner margin.
pub fn section_card<R>(
    ui: &mut egui::Ui,
    title: &str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(HEADER_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            if !title.is_empty() {
                ui.label(egui::RichText::new(title).color(AMBER).strong().size(13.0));
                ui.add_space(4.0);
            }
            add_contents(ui)
        })
        .inner
}

/// Renders a small colored status badge.
pub fn vice_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).strong().size(11.0));
        });
}

