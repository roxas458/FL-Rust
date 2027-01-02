use eframe::egui;

pub(crate) fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();

    let color = |r, g, b| egui::Color32::from_rgb(r, g, b);
    let background = color(15, 18, 24);
    let panel = color(22, 27, 35);
    let elevated = color(29, 36, 47);
    let inactive = color(39, 48, 62);
    let hovered = color(52, 65, 82);
    let active = color(64, 86, 108);
    let accent = color(235, 146, 70);
    let text = color(224, 230, 238);
    let muted = color(142, 154, 171);
    let border = color(57, 68, 84);

    style.visuals.panel_fill = panel;
    style.visuals.window_fill = elevated;
    style.visuals.extreme_bg_color = background;
    style.visuals.faint_bg_color = color(26, 32, 42);
    style.visuals.code_bg_color = background;
    style.visuals.hyperlink_color = color(116, 190, 220);
    style.visuals.warn_fg_color = accent;
    style.visuals.error_fg_color = color(235, 100, 105);
    style.visuals.window_stroke = egui::Stroke::new(1.0, border);
    style.visuals.selection.bg_fill = color(91, 67, 48);
    style.visuals.selection.stroke = egui::Stroke::new(1.0, accent);

    style.visuals.widgets.noninteractive.bg_fill = panel;
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, border);
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, text);
    style.visuals.widgets.inactive.bg_fill = inactive;
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, border);
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, text);
    style.visuals.widgets.hovered.bg_fill = hovered;
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, color(101, 128, 155));
    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, text);
    style.visuals.widgets.active.bg_fill = active;
    style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, accent);
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, text);
    style.visuals.widgets.open.bg_fill = elevated;
    style.visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, border);
    style.visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, text);
    style.visuals.striped = true;

    style.spacing.item_spacing = egui::vec2(7.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.interact_size = egui::vec2(26.0, 25.0);
    style.spacing.indent = 16.0;
    style.animation_time = 0.12;
    let _ = muted;
    ctx.set_style(style);
}

pub(crate) fn toolbar_icon(
    ui: &mut egui::Ui,
    kind: usize,
    active: bool,
    tip: &str,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(egui::vec2(32.0, 30.0), egui::Sense::click());
    let p = ui.painter();
    let color = egui::Color32::from_rgb(226, 232, 240);
    let accent = egui::Color32::from_rgb(235, 146, 70);
    let s = egui::Stroke::new(1.7_f32, color);
    let fill = if active {
        egui::Color32::from_rgb(91, 67, 48)
    } else if response.hovered() {
        egui::Color32::from_rgb(52, 65, 82)
    } else {
        egui::Color32::from_rgb(34, 42, 55)
    };
    p.rect_filled(r, 5.0, fill);
    p.rect_stroke(
        r,
        5.0,
        egui::Stroke::new(1.0, if active { accent } else { egui::Color32::from_rgb(57, 68, 84) }),
        egui::StrokeKind::Inside,
    );
    let q = |x: f32, y: f32| r.min + egui::vec2(x, y);
    match kind {
        0 => {
            p.add(egui::Shape::convex_polygon(
                vec![q(10.0, 7.0), q(10.0, 22.0), q(22.0, 14.5)],
                color,
                egui::Stroke::NONE,
            ));
        }
        1 => {
            p.rect_filled(
                egui::Rect::from_min_max(q(9.0, 9.0), q(20.0, 20.0)),
                1.0,
                color,
            );
        }
        2 | 3 => {
            for i in 0..3 {
                let y = 8.0 + i as f32 * 6.0;
                p.line_segment([q(6.0, y), q(23.0, y)], s);
                if kind == 3 {
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            q(8.0 + i as f32 * 5.0, y - 2.0),
                            egui::vec2(4.0, 4.0),
                        ),
                        0.0,
                        color,
                    );
                }
            }
        }
        4 => {
            for i in 0..4 {
                let x = 6.0 + i as f32 * 5.0;
                p.line_segment([q(x, 6.0), q(x, 23.0)], s);
            }
            p.line_segment([q(6.0, 23.0), q(21.0, 23.0)], s);
        }
        5 => {
            for i in 0..3 {
                let x = 8.0 + i as f32 * 6.0;
                let y = 9.0 + i as f32 * 4.0;
                p.line_segment([q(x, 5.0), q(x, 24.0)], s);
                p.rect_filled(
                    egui::Rect::from_center_size(q(x, y), egui::vec2(5.0, 4.0)),
                    1.0,
                    color,
                );
            }
        }
        _ => {
            p.add(egui::Shape::line(
                (0..21)
                    .map(|i| q(4.0 + i as f32, 14.0 + (i as f32 * 0.65).sin() * 7.0))
                    .collect(),
                s,
            ));
        }
    }
    response.on_hover_text(tip)
}

fn visible_range(
    origin: f32,
    width: f32,
    clip: egui::Rect,
    max: usize,
) -> std::ops::RangeInclusive<usize> {
    let first = ((clip.left() - origin) / width)
        .floor()
        .clamp(0.0, max as f32) as usize;
    let last = ((clip.right() - origin) / width)
        .ceil()
        .clamp(0.0, max as f32) as usize;
    first..=last
}
pub(crate) fn visible_bars(
    origin: f32,
    width: f32,
    clip: egui::Rect,
) -> std::ops::RangeInclusive<usize> {
    visible_range(origin, width, clip, 255)
}
pub(crate) fn visible_steps(
    origin: f32,
    width: f32,
    clip: egui::Rect,
) -> std::ops::RangeInclusive<usize> {
    visible_range(origin, width, clip, 4096)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroll_culls_grid() {
        let clip = egui::Rect::from_min_max(egui::pos2(100.0, 0.0), egui::pos2(200.0, 100.0));
        assert_eq!(visible_steps(0.0, 10.0, clip), 10..=20);
        assert_eq!(visible_bars(0.0, 10.0, clip), 10..=20);
    }
}
