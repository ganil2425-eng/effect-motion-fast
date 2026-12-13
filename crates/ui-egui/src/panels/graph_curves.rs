//! Visual Ease Curve Editor & Presets drawer / dockable panel (`Window ▸ Ease Curves`).
//!
//! Draws a normalized cubic-bezier `[0, 1] × [0, 1]` curve editor (supporting vertical overshoot
//! `-1.5..2.5`) with draggable `P1`/`P2` handles (`Shift` = 0.05 grid snap, `Alt` = symmetric
//! mirror, double-click = reset handle), Keyframes vs Expression apply modes, In/Both/Out side
//! selection, Read-from-selection, CSV (`cubic-bezier(...)`) copy/paste, starred favorites &
//! named custom preset library, and 25 built-in easing curves.

use effectcraft_engine::keyframe::{Interp, Keyframe};
use egui::{Align2, Color32, DragValue, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, TextEdit, WidgetInfo, pos2, vec2};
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

struct ChipSpec<'a> {
    id_key: &'a str,
    auto_key: &'a str,
    label: &'a str,
    tip: &'a str,
    active: bool,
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

fn round2(v: f64) -> f64 {
    if v.is_finite() { (v * 100.0).round() / 100.0 } else { 0.0 }
}

fn snap_step(v: f64) -> f64 {
    if v.is_finite() { (v * 20.0).round() / 20.0 } else { 0.0 }
}

fn clamp_curve(pts: [f64; 4]) -> [f64; 4] {
    [
        round2(pts[0]).clamp(0.0, 1.0),
        round2(pts[1]).clamp(-1.5, 2.5),
        round2(pts[2]).clamp(0.0, 1.0),
        round2(pts[3]).clamp(-1.5, 2.5),
    ]
}

fn flip_curve_points(pts: [f64; 4]) -> [f64; 4] {
    clamp_curve([1.0 - pts[2], 1.0 - pts[3], 1.0 - pts[0], 1.0 - pts[1]])
}

fn format_curve_csv(pts: [f64; 4]) -> String {
    let p = clamp_curve(pts);
    format!("{:.2}, {:.2}, {:.2}, {:.2}", p[0], p[1], p[2], p[3])
}

/// Parse `"0.70, 0.15, 0.54, 0.88"`, `"cubic-bezier(0.7, 0.15, 0.54, 0.88)"`, or space/semicolon
/// separated coordinates into `[x1, y1, x2, y2]`.
fn parse_curve_text(raw: &str) -> Option<[f64; 4]> {
    let cleaned = raw
        .trim()
        .trim_start_matches("cubic-bezier")
        .trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ';'));
    let nums: Vec<f64> = cleaned
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok().filter(|n| n.is_finite()))
        .collect();
    if nums.len() == 4 { Some(clamp_curve([nums[0], nums[1], nums[2], nums[3]])) } else { None }
}

fn build_bezier_expression(pts: [f64; 4]) -> String {
    let p = clamp_curve(pts);
    format!(
        "if (numKeys >= 2) {{\n\
         \x20 var n = nearestKey(time).index;\n\
         \x20 if (key(n).time > time) n--;\n\
         \x20 if (n < 1) key(1).value;\n\
         \x20 else if (n >= numKeys) key(numKeys).value;\n\
         \x20 else bezier(time, key(n).time, key(n + 1).time, key(n).value, key(n + 1).value, [{:.2}, {:.2}, {:.2}, {:.2}]);\n\
         }} else value;",
        p[0], p[1], p[2], p[3]
    )
}

fn is_favorite(favs: &[String], pts: [f64; 4]) -> bool {
    let key = format_curve_csv(pts);
    favs.iter().any(|s| s == &key)
}

fn toggle_favorite(favs: &mut Vec<String>, pts: [f64; 4]) -> bool {
    let key = format_curve_csv(pts);
    if let Some(pos) = favs.iter().position(|s| s == &key) {
        favs.remove(pos);
        false
    } else {
        favs.push(key);
        true
    }
}

fn curve_motion_summary(pts: [f64; 4]) -> &'static str {
    if approx_eq(pts, [0.0, 0.0, 1.0, 1.0]) {
        "Linear"
    } else if pts[1] < -0.02 || pts[3] > 1.02 || pts[1] > 1.02 || pts[3] < -0.02 {
        "Overshoot / Bounce"
    } else if pts[0] > 0.2 && pts[1] <= 0.2 && pts[2] < 0.8 && pts[3] >= 0.8 {
        "Smooth S-Curve"
    } else if pts[0] >= pts[1] && pts[3] >= 0.85 && pts[2] > 0.7 {
        "Slow Start -> Fast"
    } else if pts[0] <= 0.3 && pts[3] >= pts[2] {
        "Fast -> Slow"
    } else {
        "Custom Curve"
    }
}

fn save_custom_curve(custom: &mut Vec<(String, [f64; 4])>, raw_name: &str, pts: [f64; 4]) {
    let trimmed = raw_name.trim();
    let label = if trimmed.is_empty() {
        let mut n = custom.len() + 1;
        while custom.iter().any(|(existing, _)| existing.eq_ignore_ascii_case(&format!("Custom {n}"))) {
            n += 1;
        }
        format!("Custom {n}")
    } else {
        trimmed.chars().take(24).collect()
    };
    let clean = clamp_curve(pts);
    if let Some((_, slot)) = custom.iter_mut().find(|(existing, _)| existing.eq_ignore_ascii_case(&label)) {
        *slot = clean;
    } else {
        custom.push((label, clean));
    }
}

fn curve_from_key_pair(k0: &Keyframe, k1: &Keyframe) -> Option<[f64; 4]> {
    let dt = (k1.time - k0.time).seconds();
    if dt <= 1e-6 || !dt.is_finite() {
        return None;
    }
    let c0 = k0.value.components();
    let c1 = k1.value.components();
    let (dim, dv) = (0..c0.len().min(c1.len()))
        .map(|d| (d, c1[d] - c0[d]))
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap_or((0, 0.0));
    let x1 = if k0.out_interp == Interp::Bezier {
        k0.out_ease.first().map_or(1.0 / 6.0, |e| e.influence).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let y1 = if k0.out_interp == Interp::Bezier && dv.abs() > 1e-6 {
        k0.out_ease.get(dim).or_else(|| k0.out_ease.first()).map_or(0.0, |e| e.speed * dt / dv * x1.max(0.001))
    } else {
        0.0
    };
    let x2 = 1.0
        - if k1.in_interp == Interp::Bezier {
            k1.in_ease.first().map_or(1.0 / 6.0, |e| e.influence).clamp(0.0, 1.0)
        } else {
            0.0
        };
    let y2 = 1.0
        - if k1.in_interp == Interp::Bezier && dv.abs() > 1e-6 {
            k1.in_ease.get(dim).or_else(|| k1.in_ease.first()).map_or(0.0, |e| e.speed * dt / dv * (1.0 - x2).max(0.001))
        } else {
            0.0
        };
    Some(clamp_curve([x1, y1, x2, y2]))
}

fn read_curve_from_selection(app: &EffectcraftApp) -> Option<[f64; 4]> {
    let comp = app.session.active_comp()?;
    for kref in &app.session.state.selected_keys {
        let Some(layer) = comp.layer(kref.layer) else { continue };
        let Some(pr) = layer.props.find(kref.prop) else { continue };
        let Some(pos) = pr.keys.iter().position(|k| k.time == kref.time) else { continue };
        if pos + 1 < pr.keys.len()
            && let Some(pts) = curve_from_key_pair(&pr.keys[pos], &pr.keys[pos + 1])
        {
            return Some(pts);
        }
        if pos > 0
            && let Some(pts) = curve_from_key_pair(&pr.keys[pos - 1], &pr.keys[pos])
        {
            return Some(pts);
        }
    }
    None
}

fn selected_expr_targets(app: &EffectcraftApp) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for &(lid, uid) in &app.session.state.selected_props {
        let pair = (lid.0, uid);
        if !out.contains(&pair) {
            out.push(pair);
        }
    }
    if out.is_empty() {
        for k in &app.session.state.selected_keys {
            let pair = (k.layer.0, k.prop);
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
    }
    out
}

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

fn apply_target_actions(app: &EffectcraftApp, pts: [f64; 4], actions: &mut Actions) {
    let p = clamp_curve(pts);
    if app.ui.timeline.graph_curve_target == "expr" {
        let expr = build_bezier_expression(p);
        for (lid, uid) in selected_expr_targets(app) {
            actions.push(("prop.setExpression".into(), json!({ "layer": lid, "prop": uid, "expression": expr, "enabled": true })));
        }
        return;
    }
    actions.push((
        "keys.applyCurve".into(),
        json!({ "x1": p[0], "y1": p[1], "x2": p[2], "y2": p[3], "mode": app.ui.timeline.graph_curve_mode }),
    ));
}

fn clear_expr_actions(app: &EffectcraftApp, actions: &mut Actions) {
    for (lid, uid) in selected_expr_targets(app) {
        actions.push(("prop.setExpression".into(), json!({ "layer": lid, "prop": uid, "expression": "" })));
    }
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

fn paint_chip_btn(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect, ctx: &CurveCtx<'_>, spec: ChipSpec<'_>) -> bool {
    let t = app.tokens;
    let pal = ctx.pal;
    let tr_label = crate::i18n::tr(spec.label).to_string();
    let resp = ui.interact(rect, egui::Id::unique((ctx.scope, spec.id_key)), Sense::click()).on_hover_text(crate::i18n::tr(spec.tip));
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tr_label.clone()));
    app.auto.add(&format!("{}.{}", ctx.scope, spec.auto_key), rect, spec.label);
    let fill = if spec.active { pal.button_on } else if resp.hovered() { t.hover } else { pal.button };
    let fg = if spec.active { pal.button_on_text } else { pal.button_text };
    p.rect_filled(rect, 3.0, fill);
    p.text(rect.center(), Align2::CENTER_CENTER, tr_label, Tokens::ui(10.0), fg);
    resp.clicked()
}

fn draw_curve_plot(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, box_r: Rect, ctx: &CurveCtx<'_>) -> (bool, bool) {
    let t = app.tokens;
    let pal = ctx.pal;
    let mut pts = clamp_curve(app.ui.timeline.graph_curve_points);
    p.rect_filled(box_r, 3.0, pal.bg);
    p.rect_stroke(box_r, 3.0, Stroke::new(1.0, t.separator), StrokeKind::Inside);

    let yb = curve_y_bounds(pts);
    for frac in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let gx = map_pt(box_r, yb, frac, 0.0).x;
        let gy = map_pt(box_r, yb, 0.0, frac).y;
        let col = if frac == 0.0 || frac == 1.0 { pal.grid.lerp_to_gamma(t.text, 0.20) } else { pal.grid };
        p.line_segment([pos2(gx, box_r.min.y), pos2(gx, box_r.max.y)], Stroke::new(1.0, col));
        p.line_segment([pos2(box_r.min.x, gy), pos2(box_r.max.x, gy)], Stroke::new(1.0, col));
    }

    let p0 = map_pt(box_r, yb, 0.0, 0.0);
    let p3 = map_pt(box_r, yb, 1.0, 1.0);
    let p1 = map_pt(box_r, yb, pts[0], pts[1]);
    let p2 = map_pt(box_r, yb, pts[2], pts[3]);

    let summary = crate::i18n::tr(curve_motion_summary(pts));
    p.text(pos2(box_r.min.x + 5.0, box_r.min.y + 4.0), Align2::LEFT_TOP, summary, Tokens::ui(9.5), t.text_dim);
    p.text(pos2(box_r.min.x + 4.0, p0.y - 2.0), Align2::LEFT_BOTTOM, "Start", Tokens::ui(8.5), t.text_dim);
    p.text(pos2(box_r.max.x - 4.0, p3.y + 2.0), Align2::RIGHT_TOP, "End", Tokens::ui(8.5), t.text_dim);

    let curve_col = if contrast_ratio(Color32::WHITE, pal.bg) >= contrast_ratio(t.text, pal.bg) { Color32::WHITE } else { t.text };
    paint_bezier_path(&p.with_clip_rect(box_r), box_r, yb, pts, Stroke::new(2.2, curve_col), 40);

    let (shift_down, alt_down) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
    let do_snap = app.ui.timeline.graph_curve_snap ^ shift_down;
    let do_mirror = app.ui.timeline.graph_curve_mirror ^ alt_down;
    let mut changed_live = false;
    let mut released_drag = false;

    for (idx, (anchor, pos, id_tag, a_label)) in [(0, (p0, p1, "p1", "Ease Curve In Handle")), (1, (p3, p2, "p2", "Ease Curve Out Handle"))] {
        p.line_segment([anchor, pos], Stroke::new(1.4, pal.handle));
        p.circle_filled(pos, 4.5, pal.handle);
        let hr = Rect::from_center_size(pos, vec2(14.0, 14.0));
        let resp = ui.interact(hr, egui::Id::unique((ctx.scope, "curve-handle", id_tag)), Sense::click_and_drag());
        let h_name = crate::i18n::tr(a_label).to_string();
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), h_name.clone()));
        app.auto.add(&format!("{}.curves.{id_tag}", ctx.scope), hr, "Curve handle");
        if resp.hovered() || resp.dragged() {
            let hx = pts[idx * 2];
            let hy = pts[idx * 2 + 1];
            p.text(
                pos2(box_r.max.x - 5.0, box_r.min.y + 4.0),
                Align2::RIGHT_TOP,
                format!("P{} ({hx:.2}, {hy:.2})", idx + 1),
                Tokens::mono(9.5),
                pal.handle,
            );
        }
        if resp.double_clicked() {
            let mut next = pts;
            next[idx * 2] = idx as f64;
            next[idx * 2 + 1] = idx as f64;
            pts = next;
            app.ui.timeline.graph_curve_points = next;
            released_drag = true;
        } else if resp.dragged()
            && let Some(ptr) = resp.interact_pointer_pos()
        {
            let (raw_x, raw_y) = unmap_pt(box_r, yb, ptr);
            let nx = if do_snap { snap_step(raw_x) } else { round2(raw_x) };
            let ny = if do_snap { snap_step(raw_y) } else { round2(raw_y) };
            let mut next = pts;
            next[idx * 2] = nx;
            next[idx * 2 + 1] = ny;
            if do_mirror {
                let other = 1 - idx;
                next[other * 2] = 1.0 - nx;
                next[other * 2 + 1] = 1.0 - ny;
            }
            next = clamp_curve(next);
            if !approx_eq(next, pts) {
                pts = next;
                app.ui.timeline.graph_curve_points = next;
                changed_live = true;
            }
        }
        if resp.drag_stopped() {
            released_drag = true;
        }
    }
    (changed_live, released_drag)
}

fn draw_coords_row(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, row1_r: Rect, ctx: &mut CurveCtx<'_>) -> (bool, bool) {
    let mut pts = clamp_curve(app.ui.timeline.graph_curve_points);
    let mut changed = false;
    let mut committed = false;

    let read_w = 24.0;
    let csv_w = 28.0;
    let star_w = 20.0;
    let read_r = Rect::from_min_size(row1_r.min, vec2(read_w, row1_r.height()));
    let can_read = !app.session.state.selected_keys.is_empty();
    let read_spec = ChipSpec {
        id_key: "curve-read",
        auto_key: "curves.read",
        label: "<-",
        tip: "Read curve from selected keyframes",
        active: can_read,
    };
    if paint_chip_btn(app, ui, p, read_r, ctx, read_spec) {
        if let Some(got) = read_curve_from_selection(app) {
            pts = got;
            app.ui.timeline.graph_curve_points = got;
            app.ui.timeline.graph_curve_csv = format_curve_csv(got);
            app.ui.status = crate::i18n::tr("Loaded curve from selection").to_string();
        } else {
            app.ui.status = crate::i18n::tr("Select a keyframe pair to read its curve").to_string();
        }
    }

    let star_r = Rect::from_min_size(pos2(row1_r.max.x - star_w, row1_r.min.y), vec2(star_w, row1_r.height()));
    let csv_r = Rect::from_min_size(pos2(star_r.min.x - csv_w - 2.0, row1_r.min.y), vec2(csv_w, row1_r.height()));
    let mid_r = Rect::from_min_max(pos2(read_r.max.x + 3.0, row1_r.min.y), pos2(csv_r.min.x - 3.0, row1_r.max.y));

    if app.ui.timeline.graph_curve_csv_open {
        if app.ui.timeline.graph_curve_csv.is_empty() {
            app.ui.timeline.graph_curve_csv = format_curve_csv(pts);
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(mid_r), |ui| {
            let edit = TextEdit::singleline(&mut app.ui.timeline.graph_curve_csv)
                .id(egui::Id::unique((ctx.scope, "curve-csv-input")))
                .hint_text("0.42, 0.00, 0.58, 1.00")
                .font(Tokens::mono(10.0))
                .desired_width(mid_r.width());
            let resp = ui
                .add_sized(mid_r.size(), edit)
                .on_hover_text(crate::i18n::tr("Paste or edit cubic-bezier coordinates (x1, y1, x2, y2)"));
            if resp.changed()
                && let Some(parsed) = parse_curve_text(&app.ui.timeline.graph_curve_csv)
            {
                pts = parsed;
                changed = true;
            }
            if resp.lost_focus() {
                committed = true;
            }
        });
    } else {
        ui.scope_builder(egui::UiBuilder::new().max_rect(mid_r), |ui| {
            let each_w = ((mid_r.width() - 9.0) / 4.0).max(20.0);
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().interact_size.x = each_w;
            ui.horizontal(|ui| {
                let specs = [
                    (0, "X1", 0.0..=1.0, "Horizontal handle 1 (0 to 1)"),
                    (1, "Y1", -1.5..=2.5, "Vertical handle 1 (overshoot outside 0..1)"),
                    (2, "X2", 0.0..=1.0, "Horizontal handle 2 (0 to 1)"),
                    (3, "Y2", -1.5..=2.5, "Vertical handle 2 (overshoot outside 0..1)"),
                ];
                for (i, axis, range, tip) in specs {
                    let mut v = pts[i];
                    let resp = ui
                        .add_sized(vec2(each_w, 18.0), crate::widgets::drag_value(DragValue::new(&mut v).speed(0.01).range(range).fixed_decimals(2)))
                        .on_hover_text(format!("{axis}: {tip}"));
                    if resp.changed() {
                        pts[i] = round2(v);
                        changed = true;
                    }
                    if resp.drag_stopped() || resp.lost_focus() {
                        committed = true;
                    }
                }
            });
        });
    }

    let csv_spec = ChipSpec {
        id_key: "curve-csv-toggle",
        auto_key: "curves.csv",
        label: "CSV",
        tip: "Edit or paste cubic-bezier text (x1, y1, x2, y2)",
        active: app.ui.timeline.graph_curve_csv_open,
    };
    if paint_chip_btn(app, ui, p, csv_r, ctx, csv_spec) {
        let next = !app.ui.timeline.graph_curve_csv_open;
        app.ui.timeline.graph_curve_csv_open = next;
        if next {
            app.ui.timeline.graph_curve_csv = format_curve_csv(pts);
        }
    }

    let fav_on = is_favorite(&app.ui.timeline.graph_curve_favorites, pts);
    let fav_spec = ChipSpec {
        id_key: "curve-fav",
        auto_key: "curves.favorite",
        label: "★",
        tip: "Toggle star favorite for current curve",
        active: fav_on,
    };
    if paint_chip_btn(app, ui, p, star_r, ctx, fav_spec) {
        toggle_favorite(&mut app.ui.timeline.graph_curve_favorites, pts);
    }

    if changed {
        app.ui.timeline.graph_curve_points = clamp_curve(pts);
    }
    (changed, committed)
}

fn draw_tools_and_save_rows(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, box_r: Rect, ctx: &mut CurveCtx<'_>) {
    let pts = clamp_curve(app.ui.timeline.graph_curve_points);
    let live = app.ui.timeline.graph_curve_live;
    let has_target = !app.session.state.selected_keys.is_empty() || !app.session.state.selected_props.is_empty();
    let row2_y = box_r.max.y + 25.0;
    let gap = 2.0;
    let bw = ((box_r.width() - gap * 4.0) / 5.0).max(24.0);
    let mut x = box_r.min.x;

    let flip = ChipSpec { id_key: "curve-flip", auto_key: "curves.flip", label: "Flip", tip: "Reverse In and Out handles", active: false };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row2_y), vec2(bw, 17.0)), ctx, flip) {
        let flipped = flip_curve_points(pts);
        app.ui.timeline.graph_curve_points = flipped;
        app.ui.timeline.graph_curve_csv = format_curve_csv(flipped);
        if live && has_target {
            apply_target_actions(app, flipped, ctx.actions);
        }
    }
    x += bw + gap;

    let reset = ChipSpec { id_key: "curve-reset", auto_key: "curves.reset", label: "Reset", tip: "Reset curve back to Linear", active: false };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row2_y), vec2(bw, 17.0)), ctx, reset) {
        let linear = [0.0, 0.0, 1.0, 1.0];
        app.ui.timeline.graph_curve_points = linear;
        app.ui.timeline.graph_curve_csv = format_curve_csv(linear);
        if live && has_target {
            apply_target_actions(app, linear, ctx.actions);
        }
    }
    x += bw + gap;

    let snap_spec = ChipSpec {
        id_key: "curve-snap",
        auto_key: "curves.snap",
        label: "Snap",
        tip: "Snap handles to 0.05 grid increments (or hold Shift)",
        active: app.ui.timeline.graph_curve_snap,
    };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row2_y), vec2(bw, 17.0)), ctx, snap_spec) {
        app.ui.timeline.graph_curve_snap = !app.ui.timeline.graph_curve_snap;
    }
    x += bw + gap;

    let sym_spec = ChipSpec {
        id_key: "curve-sym",
        auto_key: "curves.mirror",
        label: "Sym",
        tip: "Mirror In & Out handles symmetrically (or hold Alt)",
        active: app.ui.timeline.graph_curve_mirror,
    };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row2_y), vec2(bw, 17.0)), ctx, sym_spec) {
        app.ui.timeline.graph_curve_mirror = !app.ui.timeline.graph_curve_mirror;
    }
    x += bw + gap;

    let copy_spec = ChipSpec {
        id_key: "curve-copy",
        auto_key: "curves.copy",
        label: "Copy",
        tip: "Copy cubic-bezier coordinates to clipboard",
        active: false,
    };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row2_y), vec2(bw, 17.0)), ctx, copy_spec) {
        let csv = format_curve_csv(pts);
        ui.ctx().copy_text(csv.clone());
        app.ui.status = crate::i18n::tr_args("Copied curve: {}", &[&csv]);
    }

    let row3_y = row2_y + 20.0;
    let save_w = 24.0;
    let name_w = (box_r.width() - save_w - 3.0).max(40.0);
    let name_r = Rect::from_min_size(pos2(box_r.min.x, row3_y), vec2(name_w, 18.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(name_r), |ui| {
        let edit = TextEdit::singleline(&mut app.ui.timeline.graph_curve_name)
            .id(egui::Id::unique((ctx.scope, "curve-name")))
            .hint_text("Custom preset name")
            .font(Tokens::ui(10.0))
            .desired_width(name_w);
        ui.add_sized(vec2(name_w, 18.0), edit).on_hover_text(crate::i18n::tr("Custom curve preset name (optional)"));
    });
    let save_r = Rect::from_min_size(pos2(box_r.max.x - save_w, row3_y), vec2(save_w, 18.0));
    let save = ChipSpec { id_key: "curve-save-custom", auto_key: "curves.save", label: "+", tip: "Save current curve as custom preset", active: false };
    if paint_chip_btn(app, ui, p, save_r, ctx, save) {
        save_custom_curve(&mut app.ui.timeline.graph_curve_custom, &app.ui.timeline.graph_curve_name, pts);
        app.ui.timeline.graph_curve_name.clear();
    }
}

fn draw_mode_apply_row(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, row_bounds: (Rect, Rect), ctx: &mut CurveCtx<'_>) {
    let (left, box_r) = row_bounds;
    let t = app.tokens;
    let pal = ctx.pal;
    let pts = clamp_curve(app.ui.timeline.graph_curve_points);
    let expr_mode = app.ui.timeline.graph_curve_target == "expr";
    let has_keys = !app.session.state.selected_keys.is_empty();
    let has_expr_targets = !selected_expr_targets(app).is_empty();
    let can_apply = if expr_mode { has_expr_targets } else { has_keys };
    let live = app.ui.timeline.graph_curve_live;
    let row4_top = left.max.y - 22.0;
    let mut x = box_r.min.x;

    let k_spec = ChipSpec {
        id_key: "target-keys",
        auto_key: "curves.target.keys",
        label: "Keys",
        tip: "Apply curve directly to selected keyframe handles",
        active: !expr_mode,
    };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row4_top), vec2(26.0, 19.0)), ctx, k_spec) {
        app.ui.timeline.graph_curve_target = "keys".into();
    }
    x += 28.0;

    let e_spec = ChipSpec {
        id_key: "target-expr",
        auto_key: "curves.target.expr",
        label: "Expr",
        tip: "Apply native cubic-bezier easing expression across keyframes",
        active: expr_mode,
    };
    if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row4_top), vec2(26.0, 19.0)), ctx, e_spec) {
        app.ui.timeline.graph_curve_target = "expr".into();
    }
    x += 29.0;

    if expr_mode {
        let off_spec = ChipSpec {
            id_key: "expr-clear",
            auto_key: "curves.exprClear",
            label: "Off",
            tip: "Remove expression from selected properties",
            active: false,
        };
        if paint_chip_btn(app, ui, p, Rect::from_min_size(pos2(x, row4_top), vec2(24.0, 19.0)), ctx, off_spec) && has_expr_targets {
            clear_expr_actions(app, ctx.actions);
        }
        x += 27.0;
    } else {
        for (mode, label, bw, tip) in [
            ("in", "In", 16.0, "Ease incoming side of selected keys"),
            ("both", "Both", 24.0, "Ease both sides of selected keys"),
            ("out", "Out", 20.0, "Ease outgoing side of selected keys"),
        ] {
            let br = Rect::from_min_size(pos2(x, row4_top), vec2(bw, 19.0));
            let spec = ChipSpec {
                id_key: mode,
                auto_key: &format!("curves.mode.{mode}"),
                label,
                tip,
                active: app.ui.timeline.graph_curve_mode == mode,
            };
            if paint_chip_btn(app, ui, p, br, ctx, spec) {
                app.ui.timeline.graph_curve_mode = mode.into();
            }
            x += bw + 1.0;
        }
        let live_r = Rect::from_min_size(pos2(x + 1.0, row4_top), vec2(23.0, 19.0));
        let live_spec = ChipSpec {
            id_key: "curve-live",
            auto_key: "curves.live",
            label: "Live",
            tip: "Apply curve immediately while dragging handles or numbers",
            active: live,
        };
        if paint_chip_btn(app, ui, p, live_r, ctx, live_spec) {
            app.ui.timeline.graph_curve_live = !live;
            if !live && can_apply {
                apply_target_actions(app, pts, ctx.actions);
            }
        }
        x = live_r.max.x + 3.0;
    }

    let apply_x = x.min(box_r.max.x - 32.0);
    let apply_r = Rect::from_min_max(pos2(apply_x, row4_top), pos2(box_r.max.x, row4_top + 19.0));
    let apply_tip = if !can_apply {
        "Select keyframes or properties in the timeline first"
    } else if expr_mode {
        "Apply cubic-bezier expression to selected properties"
    } else {
        "Apply curve to selected keyframes"
    };
    let apply_label = crate::i18n::tr("Apply").to_string();
    let apply_resp = ui
        .interact(apply_r, egui::Id::unique((ctx.scope, "curve-apply")), Sense::click())
        .on_hover_text(crate::i18n::tr(apply_tip));
    apply_resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), apply_label.clone()));
    app.auto.add(&format!("{}.curves.apply", ctx.scope), apply_r, "Apply");
    let apply_bg = if !can_apply { pal.button } else if apply_resp.hovered() { t.accent_hover } else { t.accent };
    let apply_fg = if !can_apply {
        t.text_dim
    } else if contrast_ratio(Color32::WHITE, apply_bg) >= contrast_ratio(t.text, apply_bg) {
        Color32::WHITE
    } else {
        t.text
    };
    p.rect_filled(apply_r, 3.0, apply_bg);
    p.text(apply_r.center(), Align2::CENTER_CENTER, apply_label, Tokens::ui(10.0), apply_fg);
    if apply_resp.clicked() && can_apply {
        apply_target_actions(app, pts, ctx.actions);
    }
}

fn draw_editor_left(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, left: Rect, ctx: &mut CurveCtx<'_>) {
    let controls_h = 92.0;
    let box_r = Rect::from_min_max(left.min + vec2(8.0, 8.0), pos2(left.max.x - 8.0, (left.max.y - controls_h).max(left.min.y + 44.0)));
    let (plot_live, plot_done) = draw_curve_plot(app, ui, p, box_r, ctx);
    let row1_r = Rect::from_min_max(pos2(box_r.min.x, box_r.max.y + 4.0), pos2(box_r.max.x, box_r.max.y + 22.0));
    let (coord_live, coord_done) = draw_coords_row(app, ui, p, row1_r, ctx);

    let can_apply = if app.ui.timeline.graph_curve_target == "expr" {
        !selected_expr_targets(app).is_empty()
    } else {
        !app.session.state.selected_keys.is_empty()
    };
    let live = app.ui.timeline.graph_curve_live;
    if can_apply && (((plot_live || coord_live) && live) || plot_done || coord_done) {
        let pts = clamp_curve(app.ui.timeline.graph_curve_points);
        apply_target_actions(app, pts, ctx.actions);
    }

    draw_tools_and_save_rows(app, ui, p, box_r, ctx);
    draw_mode_apply_row(app, ui, p, (left, box_r), ctx);
}

fn draw_preset_tabs(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, tabs_r: Rect, ctx: &mut CurveCtx<'_>) {
    let saved_tab = app.ui.timeline.graph_curve_tab == "saved";
    let half = ((tabs_r.width() - 4.0) * 0.5).max(36.0);
    let lib_r = Rect::from_min_size(pos2(tabs_r.min.x, tabs_r.min.y + 2.0), vec2(half, tabs_r.height() - 4.0));
    let sav_r = Rect::from_min_size(pos2(lib_r.max.x + 4.0, tabs_r.min.y + 2.0), vec2(half, tabs_r.height() - 4.0));
    let lib_spec = ChipSpec {
        id_key: "tab-library",
        auto_key: "curves.tab.library",
        label: "Library",
        tip: "Show all 25 standard curves and custom presets",
        active: !saved_tab,
    };
    if paint_chip_btn(app, ui, p, lib_r, ctx, lib_spec) {
        app.ui.timeline.graph_curve_tab = "library".into();
    }
    let sav_spec = ChipSpec {
        id_key: "tab-saved",
        auto_key: "curves.tab.saved",
        label: "★ Saved",
        tip: "Show starred favorites and saved custom presets",
        active: saved_tab,
    };
    if paint_chip_btn(app, ui, p, sav_r, ctx, sav_spec) {
        app.ui.timeline.graph_curve_tab = "saved".into();
    }
}

fn preset_entries(app: &EffectcraftApp) -> Vec<(Option<&'static str>, String, [f64; 4], Option<usize>)> {
    let saved_only = app.ui.timeline.graph_curve_tab == "saved";
    let favs = &app.ui.timeline.graph_curve_favorites;
    let mut entries = Vec::new();
    for pr in PRESETS {
        if !saved_only || is_favorite(favs, pr.pts) {
            entries.push((Some(pr.id), pr.label.to_string(), pr.pts, None));
        }
    }
    for (idx, (name, pts)) in app.ui.timeline.graph_curve_custom.iter().enumerate() {
        entries.push((None, name.clone(), *pts, Some(idx)));
    }
    if saved_only {
        for (i, csv) in favs.iter().enumerate() {
            let Some(pts) = parse_curve_text(csv) else { continue };
            if !entries.iter().any(|(_, _, e, _)| approx_eq(*e, pts)) {
                entries.push((None, format!("Starred {}", i + 1), pts, None));
            }
        }
    }
    entries
}

fn draw_preset_grid(app: &mut EffectcraftApp, ui: &mut egui::Ui, p: &egui::Painter, right: Rect, ctx: &mut CurveCtx<'_>) {
    let t = app.tokens;
    let pal = ctx.pal;
    let tabs_r = Rect::from_min_max(pos2(right.min.x + 4.0, right.min.y + 4.0), pos2(right.max.x - 4.0, right.min.y + 24.0));
    draw_preset_tabs(app, ui, p, tabs_r, ctx);
    let grid_area = Rect::from_min_max(pos2(right.min.x, tabs_r.max.y + 2.0), right.max);

    let active_pts = app.ui.timeline.graph_curve_points;
    let entries = preset_entries(app);
    if entries.is_empty() {
        p.text(grid_area.center(), Align2::CENTER_CENTER, crate::i18n::tr("Click ★ or + to save curves here"), Tokens::ui(10.0), t.text_dim);
        return;
    }

    let mut clicked: Option<[f64; 4]> = None;
    let mut remove_custom: Option<usize> = None;

    ui.scope_builder(egui::UiBuilder::new().max_rect(grid_area), |ui| {
        egui::ScrollArea::vertical().id_salt(("graph-curves-grid", ctx.scope)).show(ui, |ui| {
            let cell_w = 50.0;
            let cell_h = 54.0;
            let cols = ((grid_area.width() - 10.0) / cell_w).floor().max(2.0) as usize;
            let gap = 4.0;
            let rows = entries.len().div_ceil(cols);
            let total_h = rows as f32 * (cell_h + gap) + 6.0;
            let (grid_rect, _) = ui.allocate_exact_size(vec2(grid_area.width() - 6.0, total_h), Sense::hover());
            let gp = ui.painter_at(grid_rect);
            let line_col = if contrast_ratio(Color32::WHITE, pal.bg) >= contrast_ratio(t.text, pal.bg) { Color32::WHITE } else { t.text };

            for (i, (preset_id, label, pts, custom_idx)) in entries.iter().enumerate() {
                let (col_i, row_i) = (i % cols, i / cols);
                let x0 = grid_rect.min.x + 4.0 + col_i as f32 * cell_w;
                let y0 = grid_rect.min.y + 4.0 + row_i as f32 * (cell_h + gap);
                let card = Rect::from_min_size(pos2(x0, y0), vec2(cell_w - 4.0, cell_h));
                let thumb = Rect::from_min_max(card.min + vec2(5.0, 5.0), pos2(card.max.x - 5.0, card.max.y - 16.0));
                let is_on = approx_eq(active_pts, *pts);
                let id_suffix = custom_idx.map_or_else(|| preset_id.unwrap_or(label.as_str()).to_string(), |k| format!("custom-{k}"));
                let shown = crate::i18n::tr(label).to_string();
                let resp = ui
                    .interact(card, egui::Id::unique((ctx.scope, "curve-card", &id_suffix)), Sense::click())
                    .on_hover_text(shown.as_str());
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), shown.clone()));
                app.auto.add(&format!("{}.curves.preset.{id_suffix}", ctx.scope), card, label);

                let bg = if is_on { pal.button_on } else if resp.hovered() { t.hover } else { t.field_bg };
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

                if is_favorite(&app.ui.timeline.graph_curve_favorites, *pts) {
                    gp.text(pos2(card.min.x + 3.0, card.min.y + 1.0), Align2::LEFT_TOP, "★", Tokens::ui(8.5), pal.handle);
                }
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
        app.ui.timeline.graph_curve_csv = format_curve_csv(pts);
        let can_apply = if app.ui.timeline.graph_curve_target == "expr" {
            !selected_expr_targets(app).is_empty()
        } else {
            !app.session.state.selected_keys.is_empty()
        };
        if can_apply {
            apply_target_actions(app, pts, ctx.actions);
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
    let left_w = (body.width() * 0.48).clamp(174.0, 240.0);
    let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
    let right = Rect::from_min_max(pos2(left.max.x + 1.0, body.min.y), body.max);
    p.line_segment([left.right_top(), left.right_bottom()], Stroke::new(1.0, t.separator));

    let mut ctx = CurveCtx { scope: "timeline.graph", pal, actions };
    draw_editor_left(app, ui, p, left, &mut ctx);
    draw_preset_grid(app, ui, p, right, &mut ctx);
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
    let np = app.session.state.selected_props.len();
    let msg = if n > 0 {
        crate::i18n::tr_args("{} keyframes selected", &[&n])
    } else if np > 0 {
        crate::i18n::tr_args("{} properties selected", &[&np])
    } else {
        crate::i18n::tr("Select keyframes or properties in Timeline").to_string()
    };
    p.text(pos2(hdr.min.x + 10.0, hdr.center().y), Align2::LEFT_CENTER, msg, Tokens::ui(11.0), t.text_dim);

    let body = Rect::from_min_max(pos2(rect.min.x, hdr.max.y + 1.0), rect.max);
    if body.height() < 60.0 || body.width() < 60.0 {
        return;
    }

    let mut actions = Actions::new();
    let mut ctx = CurveCtx { scope: "easeCurves", pal: &pal, actions: &mut actions };
    if body.width() >= 348.0 {
        let left_w = (body.width() * 0.48).clamp(174.0, 248.0);
        let left = Rect::from_min_max(body.min, pos2(body.min.x + left_w, body.max.y));
        let right = Rect::from_min_max(pos2(left.max.x + 1.0, body.min.y), body.max);
        p.line_segment([left.right_top(), left.right_bottom()], Stroke::new(1.0, t.separator));
        draw_editor_left(app, ui, &p, left, &mut ctx);
        draw_preset_grid(app, ui, &p, right, &mut ctx);
    } else {
        let top_h = (body.height() * 0.54).clamp(192.0, 265.0).min(body.height() * 0.66);
        let top = Rect::from_min_max(body.min, pos2(body.max.x, body.min.y + top_h));
        let bottom = Rect::from_min_max(pos2(body.min.x, top.max.y + 1.0), body.max);
        p.line_segment([top.left_bottom(), top.right_bottom()], Stroke::new(1.0, t.separator));
        draw_editor_left(app, ui, &p, top, &mut ctx);
        draw_preset_grid(app, ui, &p, bottom, &mut ctx);
    }

    for (cmd, params) in actions {
        match app.session.execute(&cmd, params) {
            Ok(_) => {
                app.ui.status = crate::i18n::tr(if cmd == "prop.setExpression" {
                    "Updated curve expression"
                } else {
                    "Applied easing curve"
                })
                .to_string();
            }
            Err(e) => app.ui.status = e.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use effectcraft_engine::keyframe::{Ease, Value as KV};
    use effectcraft_engine::time::Tick;
    use std::collections::HashSet;

    #[test]
    fn flip_curve_reverses_in_and_out_handles_and_double_flip_restores() {
        let ease_in = [0.42, 0.0, 1.0, 1.0];
        let flipped = flip_curve_points(ease_in);
        assert!(approx_eq(flipped, [0.0, 0.0, 0.58, 1.0]), "{flipped:?}");
        assert!(approx_eq(flip_curve_points(flipped), ease_in));

        let back_out = [0.34, 1.56, 0.64, 1.0];
        let back_flipped = flip_curve_points(back_out);
        assert!(approx_eq(back_flipped, [0.36, 0.0, 0.66, -0.56]), "{back_flipped:?}");
    }

    #[test]
    fn save_custom_curve_names_updates_and_clamps() {
        let mut custom = Vec::new();
        save_custom_curve(&mut custom, "", [0.2, 0.0, 0.8, 1.0]);
        assert_eq!(custom[0].0, "Custom 1");

        save_custom_curve(&mut custom, "  My Snap  ", [0.1, 1.8, 0.9, 1.0]);
        assert_eq!(custom[1].0, "My Snap");
        assert!(approx_eq(custom[1].1, [0.1, 1.8, 0.9, 1.0]));

        // Case-insensitive overwrite updates points cleanly instead of duplicating.
        save_custom_curve(&mut custom, "my snap", [1.4, 3.0, -0.2, -2.0]);
        assert_eq!(custom.len(), 2);
        assert!(approx_eq(custom[1].1, [1.0, 2.5, 0.0, -1.5]));
    }

    #[test]
    fn preset_ids_are_unique_and_summaries_classify_shapes() {
        let ids: HashSet<&str> = PRESETS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        assert_eq!(curve_motion_summary([0.0, 0.0, 1.0, 1.0]), "Linear");
        assert_eq!(curve_motion_summary([0.34, 1.56, 0.64, 1.0]), "Overshoot / Bounce");
        assert_eq!(curve_motion_summary([0.42, 0.0, 0.58, 1.0]), "Smooth S-Curve");
    }

    #[test]
    fn csv_parse_snap_favorites_and_expr_generation_work() {
        assert_eq!(parse_curve_text("0.70, 0.15, 0.54, 0.88"), Some([0.70, 0.15, 0.54, 0.88]));
        assert_eq!(parse_curve_text("cubic-bezier(0.34, 1.56, 0.64, 1)"), Some([0.34, 1.56, 0.64, 1.0]));
        assert_eq!(parse_curve_text("bad input"), None);
        assert_eq!(snap_step(0.42), 0.40);
        assert_eq!(snap_step(0.58), 0.60);

        let mut favs = Vec::new();
        assert!(toggle_favorite(&mut favs, [0.70, 0.15, 0.54, 0.88]));
        assert!(is_favorite(&favs, [0.70, 0.15, 0.54, 0.88]));
        assert!(!toggle_favorite(&mut favs, [0.70, 0.15, 0.54, 0.88]));
        assert!(favs.is_empty());

        let expr = build_bezier_expression([0.70, 0.15, 0.54, 0.88]);
        assert!(expr.contains("bezier(time, key(n).time, key(n + 1).time") && expr.contains("[0.70, 0.15, 0.54, 0.88]"), "{expr}");
    }

    #[test]
    fn read_curve_from_key_pair_recovers_handles() {
        let mut k0 = Keyframe::new(Tick::ZERO, KV::Scalar(0.0));
        k0.out_interp = Interp::Bezier;
        k0.out_ease = vec![Ease { speed: 0.0, influence: 0.42 }];
        let mut k1 = Keyframe::new(Tick::from_seconds_f64(1.0), KV::Scalar(100.0));
        k1.in_interp = Interp::Bezier;
        k1.in_ease = vec![Ease { speed: 0.0, influence: 0.42 }];
        let got = curve_from_key_pair(&k0, &k1).unwrap();
        assert!(approx_eq(got, [0.42, 0.0, 0.58, 1.0]), "{got:?}");
    }
}
