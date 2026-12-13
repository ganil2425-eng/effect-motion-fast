//! Visual Ease Curve Editor & Presets drawer / dockable panel (`Window ▸ Ease Curves`).
//!
//! Draws a normalized cubic-bezier `[0, 1] × [0, 1]` curve editor with two draggable handles
//! (`x1, y1, x2, y2`), In/Both/Out side toggles, Apply button, and a visual grid of 25 standard
//! easing presets plus user-saved custom curves. Every edit dispatches `keys.applyCurve`.

use egui::{Align2, Color32, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, WidgetInfo, pos2, vec2};
use serde_json::json;

use super::graph::GraphPalette;
use crate::EffectcraftApp;
use crate::theme::{Tokens, contrast_ratio};

type Actions = Vec<(String, serde_json::Value)>;

struct CurveCtx<'a> {
    scope: &'a str,
    pal: &'a GraphPalette,
    actions: &'a mut Actions,
}

#[derive(Clone, Copy)]
pub(crate) struct CurvePreset {
    pub id: &'static str,
    pub label: &'static str,
    pub pts: [f64; 4],
}

pub(crate) const PRESETS: &[CurvePreset] = &[
    CurvePreset { id: "linear", label: "Linear", pts: [0.00, 0.00, 1.00, 1.00] },
    CurvePreset { id: "easeIn", label: "Ease In", pts: [0.42, 0.00, 1.00, 1.00] },
    CurvePreset { id: "easeOut", label: "Ease Out", pts: [0.00, 0.00, 0.58, 1.00] },
    CurvePreset { id: "ease", label: "Ease", pts: [0.42, 0.00, 0.58, 1.00] },
    CurvePreset { id: "quadIn", label: "Quad In", pts: [0.11, 0.00, 0.50, 0.00] },
    CurvePreset { id: "quadOut", label: "Quad Out", pts: [0.50, 1.00, 0.89, 1.00] },
    CurvePreset { id: "quad", label: "Quad", pts: [0.45, 0.00, 0.55, 1.00] },
    CurvePreset { id: "cubicIn", label: "Cubic In", pts: [0.32, 0.00, 0.67, 0.00] },
    CurvePreset { id: "cubicOut", label: "Cubic Out", pts: [0.33, 1.00, 0.68, 1.00] },
    CurvePreset { id: "cubic", label: "Cubic", pts: [0.65, 0.00, 0.35, 1.00] },
    CurvePreset { id: "quartIn", label: "Quart In", pts: [0.50, 0.00, 0.75, 0.00] },
    CurvePreset { id: "quartOut", label: "Quart Out", pts: [0.25, 1.00, 0.50, 1.00] },
    CurvePreset { id: "quart", label: "Quart", pts: [0.76, 0.00, 0.24, 1.00] },
    CurvePreset { id: "quintIn", label: "Quint In", pts: [0.64, 0.00, 0.78, 0.00] },
    CurvePreset { id: "quintOut", label: "Quint Out", pts: [0.22, 1.00, 0.36, 1.00] },
    CurvePreset { id: "quint", label: "Quint", pts: [0.83, 0.00, 0.17, 1.00] },
    CurvePreset { id: "expoIn", label: "Expo In", pts: [0.70, 0.00, 0.84, 0.00] },
    CurvePreset { id: "expoOut", label: "Expo Out", pts: [0.16, 1.00, 0.30, 1.00] },
    CurvePreset { id: "expo", label: "Expo", pts: [0.87, 0.00, 0.13, 1.00] },
    CurvePreset { id: "circIn", label: "Circ In", pts: [0.55, 0.00, 1.00, 0.45] },
    CurvePreset { id: "circOut", label: "Circ Out", pts: [0.00, 0.55, 0.45, 1.00] },
    CurvePreset { id: "circ", label: "Circ", pts: [0.85, 0.00, 0.15, 1.00] },
    CurvePreset { id: "backIn", label: "Back In", pts: [0.36, 0.00, 0.66, -0.56] },
    CurvePreset { id: "backOut", label: "Back Out", pts: [0.34, 1.56, 0.64, 1.00] },
    CurvePreset { id: "back", label: "Back", pts: [0.68, -0.60, 0.32, 1.60] },
];

fn eval_cubic_point(pts: [f64; 4], u: f64) -> (f64, f64) {
    let v = 1.0 - u;
    let b1 = 3.0 * v * v * u;
    let b2 = 3.0 * v * u * u;
    let b3 = u * u * u;
    (b1 * pts[0] + b2 * pts[2] + b3, b1 * pts[1] + b2 * pts[3] + b3)
}

fn approx_eq(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (*x - y).abs() < 1e-3)
}

fn curve_y_bounds(pts: [f64; 4]) -> (f64, f64) {
    let min_y = pts[1].min(pts[3]).min(0.0);
    let max_y = pts[1].max(pts[3]).max(1.0);
    if min_y >= -0.02 && max_y <= 1.02 {
        (-0.10, 1.10)
    } else {
        ((min_y - 0.12).min(-0.65), (max_y + 0.12).max(1.65))
    }
}

fn map_pt(box_r: Rect, y_bounds: (f64, f64), x: f64, y: f64) -> Pos2 {
    let px = box_r.min.x + x as f32 * box_r.width();
    let py = box_r.max.y - ((y - y_bounds.0) / (y_bounds.1 - y_bounds.0)) as f32 * box_r.height();
    pos2(px, py)
}

fn unmap_pt(box_r: Rect, y_bounds: (f64, f64), p: Pos2) -> (f64, f64) {
    let x = ((p.x - box_r.min.x) / box_r.width().max(1.0)) as f64;
    let y = y_bounds.0 + ((box_r.max.y - p.y) / box_r.height().max(1.0)) as f64 * (y_bounds.1 - y_bounds.0);
    (x.clamp(0.0, 1.0), y.clamp(-1.5, 2.5))
}

fn apply_action(pts: [f64; 4], mode: &str, actions: &mut Actions) {
    actions.push((
        "keys.applyCurve".into(),
        json!({
            "x1": pts[0],
            "y1": pts[1],
            "x2": pts[2],
            "y2": pts[3],
            "mode": mode,
        }),
    ));
}

fn paint_bezier_path(p: &egui::Painter, box_r: Rect, y_bounds: (f64, f64), pts: [f64; 4], stroke: Stroke, steps: usize) {
    let samples: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let (x, y) = eval_cubic_point(pts, i as f64 / steps as f64);
            map_pt(box_r, y_bounds, x, y)
        })
        .collect();
    p.add(Shape::line(samples, stroke));
}

fn draw_editor_left(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, left: Rect, ctx: &mut CurveCtx<'_>) {
    let t = app.tokens;
    let pal = ctx.pal;
    let pts = app.ui.timeline.graph_curve_points;
    let has_keys = !app.session.state.selected_keys.is_empty();
    let controls_h = 54.0;
    let box_r = Rect::from_min_max(left.min + vec2(8.0, 8.0), pos2(left.max.x - 8.0, (left.max.y - controls_h).max(left.min.y + 40.0)));
    p.rect_filled(box_r, 3.0, pal.bg);
    p.rect_stroke(box_r, 3.0, Stroke::new(1.0, t.separator), StrokeKind::Inside);

    let yb = curve_y_bounds(pts);
    for frac in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let gx = map_pt(box_r, yb, frac, 0.0).x;
        let gy = map_pt(box_r, yb, 0.0, frac).y;
        let gcol = if frac == 0.0 || frac == 1.0 { pal.grid.lerp_to_gamma(t.text, 0.14) } else { pal.grid };
        p.line_segment([pos2(gx, box_r.min.y), pos2(gx, box_r.max.y)], Stroke::new(1.0, gcol));
        p.line_segment([pos2(box_r.min.x, gy), pos2(box_r.max.x, gy)], Stroke::new(1.0, gcol));
    }

    let p0 = map_pt(box_r, yb, 0.0, 0.0);
    let p3 = map_pt(box_r, yb, 1.0, 1.0);
    let p1 = map_pt(box_r, yb, pts[0], pts[1]);
    let p2 = map_pt(box_r, yb, pts[2], pts[3]);

    let curve_col = if contrast_ratio(Color32::WHITE, pal.bg) >= contrast_ratio(t.text, pal.bg) { Color32::WHITE } else { t.text };
    paint_bezier_path(&p.with_clip_rect(box_r), box_r, yb, pts, Stroke::new(2.2, curve_col), 40);

    // Handle arms and draggable knobs.
    for (idx, (anchor, pos, id_tag, a_label)) in [
        (0, (p0, p1, "p1", "Ease Curve In Handle")),
        (1, (p3, p2, "p2", "Ease Curve Out Handle")),
    ]
    .into_iter()
    {
        p.line_segment([anchor, pos], Stroke::new(1.4, pal.handle));
        p.circle_filled(pos, 4.5, pal.handle);
        let hr = Rect::from_center_size(pos, vec2(14.0, 14.0));
        let resp = ui.interact(hr, egui::Id::unique((ctx.scope, "curve-handle", id_tag)), Sense::click_and_drag());
        let h_name = crate::i18n::tr(a_label).to_string();
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), h_name.clone()));
        app.auto.add(&format!("{}.curves.{id_tag}", ctx.scope), hr, "Curve handle");
        if resp.dragged()
            && let Some(ptr) = resp.interact_pointer_pos()
        {
            let (nx, ny) = unmap_pt(box_r, yb, ptr);
            let mut next = app.ui.timeline.graph_curve_points;
            next[idx * 2] = (nx * 100.0).round() / 100.0;
            next[idx * 2 + 1] = (ny * 100.0).round() / 100.0;
            app.ui.timeline.graph_curve_points = next;
        }
        if resp.drag_stopped() && has_keys {
            apply_action(app.ui.timeline.graph_curve_points, &app.ui.timeline.graph_curve_mode, ctx.actions);
        }
    }

    // Numeric cubic-bezier readout + Save custom preset button.
    let info_y = box_r.max.y + 13.0;
    let readout = format!("{:.2}, {:.2}, {:.2}, {:.2}", pts[0], pts[1], pts[2], pts[3]);
    p.text(pos2(box_r.min.x, info_y), Align2::LEFT_CENTER, readout, Tokens::ui(10.5), t.text_dim);
    let save_r = Rect::from_center_size(pos2(box_r.max.x - 16.0, info_y), vec2(32.0, 16.0));
    let save_tip = crate::i18n::tr("Save curve as custom preset").to_string();
    let save_resp = ui
        .interact(save_r, egui::Id::unique((ctx.scope, "curve-save-custom")), Sense::click())
        .on_hover_text(save_tip.as_str());
    save_resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), save_tip.clone()));
    app.auto.add(&format!("{}.curves.save", ctx.scope), save_r, "Save Curve");
    let save_fill = if save_resp.hovered() { t.hover } else { pal.button };
    p.rect_filled(save_r, 3.0, save_fill);
    p.text(save_r.center(), Align2::CENTER_CENTER, "+", Tokens::ui(11.0), pal.button_text);
    let already_saved =
        PRESETS.iter().any(|pr| approx_eq(pr.pts, pts)) || app.ui.timeline.graph_curve_custom.iter().any(|(_, c)| approx_eq(*c, pts));
    if save_resp.clicked() && !already_saved {
        let idx = app.ui.timeline.graph_curve_custom.len() + 1;
        app.ui.timeline.graph_curve_custom.push((format!("Custom {idx}"), pts));
    }

    // Mode toggles (In | Both | Out) + Apply primary button.
    let row_y = left.max.y - 14.0;
    let mut x = box_r.min.x;
    let modes = [
        ("in", "In", "Ease incoming side of selected keys"),
        ("both", "Both", "Ease both sides of selected keys"),
        ("out", "Out", "Ease outgoing side of selected keys"),
    ];
    for (mode, label, tip) in modes {
        let bw = 28.0;
        let br = Rect::from_min_size(pos2(x, row_y - 10.0), vec2(bw, 20.0));
        let tr_label = crate::i18n::tr(label).to_string();
        let resp = ui
            .interact(br, egui::Id::unique((ctx.scope, "curve-mode", mode)), Sense::click())
            .on_hover_text(crate::i18n::tr(tip));
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr_label.clone()));
        app.auto.add(&format!("{}.curves.mode.{mode}", ctx.scope), br, label);
        let on = app.ui.timeline.graph_curve_mode == mode;
        let fill = if on { pal.button_on } else if resp.hovered() { t.hover } else { pal.button };
        let fg = if on { pal.button_on_text } else { pal.button_text };
        p.rect_filled(br, 3.0, fill);
        p.text(br.center(), Align2::CENTER_CENTER, tr_label, Tokens::ui(10.5), fg);
        if resp.clicked() {
            app.ui.timeline.graph_curve_mode = mode.into();
        }
        x += bw + 3.0;
    }

    let apply_r = Rect::from_min_max(pos2((x + 3.0).min(box_r.max.x - 44.0), row_y - 10.0), pos2(box_r.max.x, row_y + 10.0));
    let apply_tip = if has_keys { "Apply curve to selected keyframes" } else { "Select keyframes in the timeline or graph first" };
    let apply_label = crate::i18n::tr("Apply").to_string();
    let apply_resp = ui
        .interact(apply_r, egui::Id::unique((ctx.scope, "curve-apply")), Sense::click())
        .on_hover_text(crate::i18n::tr(apply_tip));
    apply_resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), apply_label.clone()));
    app.auto.add(&format!("{}.curves.apply", ctx.scope), apply_r, "Apply");
    let apply_bg = if !has_keys {
        pal.button
    } else if apply_resp.hovered() {
        t.accent_hover
    } else {
        t.accent
    };
    let apply_fg = if !has_keys {
        t.text_dim
    } else if contrast_ratio(Color32::WHITE, apply_bg) >= contrast_ratio(t.text, apply_bg) {
        Color32::WHITE
    } else {
        t.text
    };
    p.rect_filled(apply_r, 3.0, apply_bg);
    p.text(apply_r.center(), Align2::CENTER_CENTER, apply_label, Tokens::ui(11.0), apply_fg);
    if apply_resp.clicked() && has_keys {
        apply_action(app.ui.timeline.graph_curve_points, &app.ui.timeline.graph_curve_mode, ctx.actions);
    }
}

fn draw_preset_grid(app: &mut EffectcraftApp, ui: &mut egui::Ui, right: Rect, ctx: &mut CurveCtx<'_>) {
    let t = app.tokens;
    let pal = ctx.pal;
    let active_pts = app.ui.timeline.graph_curve_points;
    let has_keys = !app.session.state.selected_keys.is_empty();
    let mode = app.ui.timeline.graph_curve_mode.clone();

    let mut entries: Vec<(String, [f64; 4], Option<usize>)> = PRESETS.iter().map(|pr| (pr.label.to_string(), pr.pts, None)).collect();
    for (idx, (name, pts)) in app.ui.timeline.graph_curve_custom.iter().enumerate() {
        entries.push((name.clone(), *pts, Some(idx)));
    }

    let mut clicked: Option<[f64; 4]> = None;
    let mut remove_custom: Option<usize> = None;

    ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
        egui::ScrollArea::vertical().id_salt(("graph-curves-grid", ctx.scope)).show(ui, |ui| {
            let cell_w = 50.0;
            let cell_h = 54.0;
            let cols = ((right.width() - 10.0) / cell_w).floor().max(2.0) as usize;
            let gap = 4.0;
            let rows = entries.len().div_ceil(cols);
            let total_h = rows as f32 * (cell_h + gap) + 6.0;
            let (grid_rect, _) = ui.allocate_exact_size(vec2(right.width() - 6.0, total_h), Sense::hover());
            let gp = ui.painter_at(grid_rect);
            let line_col = if contrast_ratio(Color32::WHITE, pal.bg) >= contrast_ratio(t.text, pal.bg) { Color32::WHITE } else { t.text };

            for (i, (label, pts, custom_idx)) in entries.iter().enumerate() {
                let (col_i, row_i) = (i % cols, i / cols);
                let x0 = grid_rect.min.x + 4.0 + col_i as f32 * cell_w;
                let y0 = grid_rect.min.y + 4.0 + row_i as f32 * (cell_h + gap);
                let card = Rect::from_min_size(pos2(x0, y0), vec2(cell_w - 4.0, cell_h));
                let thumb = Rect::from_min_max(card.min + vec2(5.0, 5.0), pos2(card.max.x - 5.0, card.max.y - 16.0));
                let is_on = approx_eq(active_pts, *pts);
                let id_suffix = custom_idx.map_or_else(|| label.clone(), |k| format!("custom-{k}"));
                let shown = crate::i18n::tr(label).to_string();
                let resp = ui
                    .interact(card, egui::Id::unique((ctx.scope, "curve-card", &id_suffix)), Sense::click())
                    .on_hover_text(shown.as_str());
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), shown.clone()));
                app.auto.add(&format!("{}.curves.preset.{id_suffix}", ctx.scope), card, label);

                let bg = if is_on {
                    pal.button_on
                } else if resp.hovered() {
                    t.hover
                } else {
                    t.field_bg
                };
                gp.rect_filled(card, 3.0, bg);
                if is_on {
                    gp.rect_stroke(card, 3.0, Stroke::new(1.0, t.accent), StrokeKind::Inside);
                }
                let stroke_col = if is_on { pal.button_on_text } else { line_col };
                let yb = curve_y_bounds(*pts);
                paint_bezier_path(&gp.with_clip_rect(thumb.expand(2.0)), thumb, yb, *pts, Stroke::new(1.5, stroke_col), 16);
                let p1 = map_pt(thumb, yb, pts[0], pts[1]);
                let p2 = map_pt(thumb, yb, pts[2], pts[3]);
                gp.circle_filled(p1, 2.0, pal.handle);
                gp.circle_filled(p2, 2.0, pal.handle);

                let text_col = if is_on { pal.button_on_text } else { t.text_dim };
                gp.text(pos2(card.center().x, card.max.y - 7.0), Align2::CENTER_CENTER, shown, Tokens::ui(9.0), text_col);

                if let Some(cidx) = custom_idx
                    && resp.hovered()
                {
                    let del_r = Rect::from_min_size(pos2(card.max.x - 13.0, card.min.y + 1.0), vec2(12.0, 12.0));
                    let del_resp = ui.interact(del_r, egui::Id::unique((ctx.scope, "curve-del", cidx)), Sense::click());
                    let del_label = crate::i18n::tr("Delete custom curve").to_string();
                    del_resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), del_label.clone()));
                    gp.text(del_r.center(), Align2::CENTER_CENTER, "×", Tokens::ui(10.0), t.text_dim);
                    if del_resp.clicked() {
                        remove_custom = Some(*cidx);
                    }
                }
                if resp.clicked() {
                    clicked = Some(*pts);
                }
            }
        });
    });

    if let Some(idx) = remove_custom
        && idx < app.ui.timeline.graph_curve_custom.len()
    {
        app.ui.timeline.graph_curve_custom.remove(idx);
    }
    if let Some(pts) = clicked {
        app.ui.timeline.graph_curve_points = pts;
        if has_keys {
            apply_action(pts, &mode, ctx.actions);
        }
    }
}

/// Draw the interactive Ease Curves drawer on the right side of the Graph Editor.
pub(crate) fn show_drawer(
    app: &mut EffectcraftApp,
    ui: &mut egui::Ui,
    p: &egui::Painter,
    area: Rect,
    pal: &GraphPalette,
    actions: &mut Actions,
) {
    let t = app.tokens;
    p.rect_filled(area, 0.0, t.panel_bg);
    p.line_segment([area.left_top(), area.left_bottom()], Stroke::new(1.0, t.separator));

    let hdr = Rect::from_min_max(area.min, pos2(area.max.x, area.min.y + 24.0));
    p.rect_filled(hdr, 0.0, t.header_bg);
    p.line_segment([hdr.left_bottom(), hdr.right_bottom()], Stroke::new(1.0, t.separator));
    p.text(pos2(hdr.min.x + 8.0, hdr.center().y), Align2::LEFT_CENTER, crate::i18n::tr("Ease Curves"), Tokens::ui(11.5), t.text);

    let close_r = Rect::from_center_size(pos2(hdr.max.x - 12.0, hdr.center().y), vec2(18.0, 18.0));
    let close_label = crate::i18n::tr("Close Ease Curves").to_string();
    let close_resp = ui.interact(close_r, egui::Id::unique(("drawer", "curve-close")), Sense::click()).on_hover_text(close_label.as_str());
    close_resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), close_label.clone()));
    app.auto.add("timeline.graph.curves.close", close_r, "Close Ease Curves");
    p.text(close_r.center(), Align2::CENTER_CENTER, "×", Tokens::ui(13.0), if close_resp.hovered() { t.text } else { t.text_dim });
    if close_resp.clicked() {
        app.ui.timeline.graph_curve_open = false;
    }

    let body = Rect::from_min_max(pos2(area.min.x + 1.0, hdr.max.y), area.max);
    let left_w = (body.width() * 0.44).clamp(150.0, 195.0);
    let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
    let right = Rect::from_min_max(pos2(left.max.x + 1.0, body.min.y), body.max);
    p.line_segment([left.right_top(), left.right_bottom()], Stroke::new(1.0, t.separator));

    let mut ctx = CurveCtx { scope: "timeline.graph", pal, actions };
    draw_editor_left(app, ui, p, left, &mut ctx);
    draw_preset_grid(app, ui, right, &mut ctx);
}

/// Standalone dockable Ease Curves panel (`Window ▸ Ease Curves`).
pub fn panel(app: &mut EffectcraftApp, ui: &mut egui::Ui, rect: Rect) {
    let t = app.tokens;
    let pal = GraphPalette::new(&t);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, t.panel_bg);

    let status_h = 22.0;
    let hdr = Rect::from_min_max(rect.min, pos2(rect.max.x, (rect.min.y + status_h).min(rect.max.y)));
    p.rect_filled(hdr, 0.0, t.header_bg);
    p.line_segment([hdr.left_bottom(), hdr.right_bottom()], Stroke::new(1.0, t.separator));
    let n = app.session.state.selected_keys.len();
    let msg = if n > 0 {
        crate::i18n::tr_args("{} keyframes selected", &[&n])
    } else {
        crate::i18n::tr("Select keyframes in Timeline or Graph Editor").to_string()
    };
    p.text(pos2(hdr.min.x + 10.0, hdr.center().y), Align2::LEFT_CENTER, msg, Tokens::ui(11.0), t.text_dim);

    let body = Rect::from_min_max(pos2(rect.min.x, hdr.max.y + 1.0), rect.max);
    if body.height() < 60.0 || body.width() < 60.0 {
        return;
    }

    let mut actions = Actions::new();
    let mut ctx = CurveCtx { scope: "easeCurves", pal: &pal, actions: &mut actions };
    if body.width() >= 340.0 {
        let left_w = (body.width() * 0.44).clamp(155.0, 220.0);
        let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
        let right = Rect::from_min_max(pos2(left.max.x + 1.0, body.min.y), body.max);
        p.line_segment([left.right_top(), left.right_bottom()], Stroke::new(1.0, t.separator));
        draw_editor_left(app, ui, &p, left, &mut ctx);
        draw_preset_grid(app, ui, right, &mut ctx);
    } else {
        let top_h = (body.height() * 0.48).clamp(150.0, 220.0).min(body.height() * 0.6);
        let top = Rect::from_min_max(body.min, pos2(body.max.x, body.min.y + top_h));
        let bottom = Rect::from_min_max(pos2(body.min.x, top.max.y + 1.0), body.max);
        p.line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(1.0, t.separator));
        draw_editor_left(app, ui, &p, top, &mut ctx);
        draw_preset_grid(app, ui, bottom, &mut ctx);
    }

    for (cmd, params) in actions {
        match app.session.execute(&cmd, params) {
            Ok(_) => app.ui.status = crate::i18n::tr("Applied easing curve").to_string(),
            Err(e) => app.ui.status = e.to_string(),
        }
    }
}
