//! Shared UI motion tokens, premultiplied color blending, rotating chevrons, and height+opacity accordions.

use crate::theme::ThemePalette;
use eframe::egui::{
    self, Color32, CursorIcon, Pos2, Rect, Response, Sense, Shape, Stroke, Vec2,
};
use std::f32::consts::FRAC_PI_2;

/// Fast micro-interactions (hover transitions, tab underlines, search drawer).
pub const DURATION_FAST: f32 = 0.12;
/// Standard transitions (accordions, segmented controls, toasts, modal backdrop).
pub const DURATION_STANDARD: f32 = 0.18;
/// Docked panel transitions (left & right sidebars).
pub const DURATION_PANEL: f32 = 0.20;

/// Returns `0.0` when reduced motion is explicitly enabled, else `base` seconds.
pub fn motion_duration(reduced_motion: &str, base: f32) -> f32 {
    if reduced_motion == "on" {
        0.0
    } else {
        base
    }
}

/// Smooth breathing pulse alpha (`0.48..=1.0`) for live/waiting status dots.
/// Returns a steady `1.0` when `reduced_motion == "on"`.
pub fn pulse_alpha(ctx: &egui::Context, reduced_motion: &str, period_secs: f32) -> f32 {
    if reduced_motion == "on" || period_secs <= 0.0 {
        return 1.0;
    }
    let t = ctx.input(|i| i.time) as f32;
    let phase = (t / period_secs) * std::f32::consts::TAU;
    let wave = 0.5 + 0.5 * phase.sin();
    ctx.request_repaint_after(std::time::Duration::from_millis(60));
    0.48 + 0.52 * wave
}

/// Premultiplied-alpha linear interpolation between two `Color32` values.
///
/// Treats `Color32::TRANSPARENT` cleanly by scaling the opaque endpoint's alpha
/// so fading in/out on light surfaces never introduces a dark fringe.
pub fn color_lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    if a == Color32::TRANSPARENT {
        return b.gamma_multiply(t);
    }
    if b == Color32::TRANSPARENT {
        return a.gamma_multiply(1.0 - t);
    }
    let lerp_u8 = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_premultiplied(
        lerp_u8(a.r(), b.r()),
        lerp_u8(a.g(), b.g()),
        lerp_u8(a.b(), b.b()),
        lerp_u8(a.a(), b.a()),
    )
}

/// Paint a crisp `1.5px` vector chevron smoothly rotated from `>` (`0.0`) to `v` (`1.0`).
pub fn paint_rotating_chevron(
    painter: &egui::Painter,
    rect: Rect,
    openness: f32,
    color: Color32,
) {
    let angle = openness.clamp(0.0, 1.0) * FRAC_PI_2;
    let (sin_a, cos_a) = angle.sin_cos();
    let s = rect.width().min(rect.height());
    let center = rect.center();
    let rot = |dx: f32, dy: f32| -> Pos2 {
        Pos2::new(
            center.x + dx * cos_a - dy * sin_a,
            center.y + dx * sin_a + dy * cos_a,
        )
    };
    let pts = vec![
        rot(-0.14 * s, -0.26 * s),
        rot(0.14 * s, 0.0),
        rot(-0.14 * s, 0.26 * s),
    ];
    painter.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}

/// Compact `22×22` accordion toggle button with smooth hover tint and rotating chevron.
pub fn chevron_toggle_button(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    openness: f32,
    tooltip: &str,
) -> Response {
    let size = Vec2::splat(22.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover_t = ui.ctx().animate_bool_with_time(
            response.id.with("hov"),
            response.hovered(),
            ui.style().animation_time,
        );
        let bg = if response.is_pointer_button_down_on() {
            palette.pressed
        } else {
            color_lerp(Color32::TRANSPARENT, palette.hover, hover_t)
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 5.0, bg);
        }
        let fg = color_lerp(palette.text_secondary, palette.text, hover_t);
        paint_rotating_chevron(ui.painter(), rect.shrink(4.0), openness, fg);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Smoothly expands and collapses vertical content using `cubic_out` height clipping and fade.
pub fn animated_accordion<R>(
    ui: &mut egui::Ui,
    id: egui::Id,
    open: bool,
    anim_time: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let t = ui.ctx().animate_bool_with_time_and_easing(
        id.with("open"),
        open,
        anim_time,
        egui::emath::easing::cubic_out,
    );
    if t <= 0.001 {
        return None;
    }

    let height_key = id.with("h");
    if t >= 0.999 {
        let resp = ui.vertical(add_contents);
        let h = resp.response.rect.height();
        if h > 1.0 {
            ui.ctx().data_mut(|d| d.insert_temp(height_key, h));
        }
        return Some(resp.inner);
    }

    let cached_h = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(height_key))
        .unwrap_or(0.0);
    if cached_h <= 1.0 {
        let resp = ui.scope(|ui| {
            ui.multiply_opacity(t);
            add_contents(ui)
        });
        let h = resp.response.rect.height();
        if h > 1.0 {
            ui.ctx().data_mut(|d| d.insert_temp(height_key, h));
        }
        return Some(resp.inner);
    }

    let avail_w = ui.available_width().max(1.0);
    let clip_h = (cached_h * t).max(1.0);
    let (clip_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, clip_h), Sense::hover());
    let content_rect = Rect::from_min_size(clip_rect.min, Vec2::new(avail_w, cached_h.max(clip_h)));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(clip_rect.intersect(ui.clip_rect()));
    child.multiply_opacity(t);
    let inner = add_contents(&mut child);
    let measured = child.min_rect().height();
    if measured > 1.0 {
        ui.ctx().data_mut(|d| d.insert_temp(height_key, measured));
    }
    Some(inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_duration_respects_reduced_motion() {
        assert_eq!(motion_duration("on", DURATION_STANDARD), 0.0);
        assert_eq!(motion_duration("system", DURATION_STANDARD), DURATION_STANDARD);
        assert_eq!(motion_duration("off", DURATION_PANEL), DURATION_PANEL);
    }

    #[test]
    fn color_lerp_handles_endpoints_and_transparent() {
        let c = Color32::WHITE;
        assert_eq!(color_lerp(Color32::TRANSPARENT, c, 0.0), Color32::TRANSPARENT);
        assert_eq!(color_lerp(Color32::TRANSPARENT, c, 1.0), c);

        let mid = color_lerp(Color32::TRANSPARENT, Color32::WHITE, 0.5);
        assert!(mid.a() > 0 && mid.a() < 255);
        // Premultiplied white at half alpha should keep r == g == b == a (no dark RGB fringe).
        assert_eq!(mid.r(), mid.a());
        assert_eq!(mid.g(), mid.a());
        assert_eq!(mid.b(), mid.a());
    }
}
