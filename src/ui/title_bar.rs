//! Icon-free Material custom window title bar (Minimize / Maximize-Restore / Close)
//! and borderless resize handles.

use crate::icons::{Icon, paint_icon};
use crate::theme::ThemePalette;
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontId, Id, LayerId, Order, PointerButton, Pos2, Rect,
    ResizeDirection, Sense, Shape, Stroke, StrokeKind, Vec2, ViewportCommand,
};

const TITLE_BAR_HEIGHT: f32 = 34.0;
const WIN_BTN_WIDTH: f32 = 44.0;
const WIN_CONTROLS_WIDTH: f32 = WIN_BTN_WIDTH * 3.0;

pub struct TitleBarView<'a> {
    pub palette: &'a ThemePalette,
    pub workspace_name: &'a str,
    pub active_session_name: Option<&'a str>,
}

pub enum TitleBarAction {
    OpenPalette,
}

/// Render the 34px frameless Material title bar with NO app icon inside it.
pub fn render_title_bar(ctx: &egui::Context, view: &TitleBarView<'_>) -> Option<TitleBarAction> {
    let p = view.palette;
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let mut action = None;

    egui::TopBottomPanel::top("custom_title_bar")
        .exact_height(TITLE_BAR_HEIGHT)
        .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::ZERO))
        .show(ctx, |ui| {
            let full_rect = ui.max_rect();
            let (bar_rect, _) = ui.allocate_exact_size(full_rect.size(), Sense::hover());

            // Bottom hairline separating title bar from workspace chrome
            ui.painter().line_segment(
                [bar_rect.left_bottom(), bar_rect.right_bottom()],
                Stroke::new(1.0_f32, p.divider),
            );

            // Right-aligned window controls: Minimize | Maximize/Restore | Close
            let close_rect = Rect::from_min_size(
                Pos2::new(bar_rect.right() - WIN_BTN_WIDTH, bar_rect.top()),
                Vec2::new(WIN_BTN_WIDTH, TITLE_BAR_HEIGHT - 1.0),
            );
            let max_rect = Rect::from_min_size(
                Pos2::new(close_rect.left() - WIN_BTN_WIDTH, bar_rect.top()),
                Vec2::new(WIN_BTN_WIDTH, TITLE_BAR_HEIGHT - 1.0),
            );
            let min_rect = Rect::from_min_size(
                Pos2::new(max_rect.left() - WIN_BTN_WIDTH, bar_rect.top()),
                Vec2::new(WIN_BTN_WIDTH, TITLE_BAR_HEIGHT - 1.0),
            );

            // Optional centered Command Palette pill when bar is wide enough
            let show_pill = bar_rect.width() >= 680.0;
            let pill_rect = if show_pill {
                let pill_w = 236.0_f32;
                let pill_h = 22.0_f32;
                let cx = bar_rect.center().x.min(min_rect.left() - pill_w * 0.5 - 16.0);
                Rect::from_center_size(Pos2::new(cx, bar_rect.center().y), Vec2::new(pill_w, pill_h))
            } else {
                Rect::NOTHING
            };

            // Non-overlapping drag regions so clicks on pill or window buttons are never stolen
            let left_drag_right = if show_pill {
                pill_rect.left() - 8.0
            } else {
                min_rect.left()
            };
            if left_drag_right > bar_rect.left() {
                let left_drag = Rect::from_min_max(
                    Pos2::new(bar_rect.left() + 6.0, bar_rect.top() + 6.0),
                    Pos2::new(left_drag_right, bar_rect.bottom()),
                );
                let resp = ui.interact(
                    left_drag,
                    Id::new("titlebar_drag_left"),
                    Sense::click_and_drag(),
                );
                if resp.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                } else if resp.drag_started_by(PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
            if show_pill && min_rect.left() > pill_rect.right() + 8.0 {
                let right_drag = Rect::from_min_max(
                    Pos2::new(pill_rect.right() + 8.0, bar_rect.top() + 6.0),
                    Pos2::new(min_rect.left(), bar_rect.bottom()),
                );
                let resp = ui.interact(
                    right_drag,
                    Id::new("titlebar_drag_right"),
                    Sense::click_and_drag(),
                );
                if resp.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                } else if resp.drag_started_by(PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }

            // Left typography ONLY (no app icon)
            let text_max_x = (left_drag_right - 10.0).max(bar_rect.left() + 60.0);
            let title_clip = Rect::from_min_max(
                Pos2::new(bar_rect.left() + 14.0, bar_rect.top()),
                Pos2::new(text_max_x, bar_rect.bottom()),
            );
            let title_painter = ui.painter().with_clip_rect(title_clip);
            let brand_galley = ui.fonts(|f| {
                f.layout_no_wrap(
                    "PORTS".to_owned(),
                    FontId::proportional(11.5),
                    p.text_secondary,
                )
            });
            let brand_pos = Pos2::new(
                title_clip.left(),
                bar_rect.center().y - brand_galley.size().y * 0.5,
            );
            let brand_right = brand_pos.x + brand_galley.size().x;
            title_painter.galley(brand_pos, brand_galley, p.text_secondary);

            let context_text = match view.active_session_name {
                Some(session) => format!("·   {} / {}", view.workspace_name, session),
                None => format!("·   {}", view.workspace_name),
            };
            let ctx_galley = ui.fonts(|f| {
                f.layout_no_wrap(context_text, FontId::proportional(11.5), p.text_muted)
            });
            let ctx_pos = Pos2::new(
                brand_right + 8.0,
                bar_rect.center().y - ctx_galley.size().y * 0.5,
            );
            title_painter.galley(ctx_pos, ctx_galley, p.text_muted);

            // Center Command Palette pill
            if show_pill {
                let pill_resp = ui
                    .interact(pill_rect, Id::new("titlebar_palette_pill"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Open Command Palette (Ctrl+K)");
                let pill_bg = if pill_resp.is_pointer_button_down_on() {
                    p.pressed
                } else if pill_resp.hovered() {
                    p.hover
                } else {
                    p.canvas
                };
                let pill_border = if pill_resp.hovered() {
                    p.text_muted
                } else {
                    p.border
                };
                ui.painter()
                    .rect_filled(pill_rect, CornerRadius::same(6), pill_bg);
                ui.painter().rect_stroke(
                    pill_rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, pill_border),
                    StrokeKind::Inside,
                );
                let search_r = Rect::from_min_size(
                    Pos2::new(pill_rect.left() + 8.0, pill_rect.center().y - 6.0),
                    Vec2::splat(12.0),
                );
                paint_icon(ui.painter(), search_r, Icon::Search, p.text_muted);

                let hint_galley = ui.fonts(|f| {
                    f.layout_no_wrap(
                        "Search commands...".to_owned(),
                        FontId::proportional(11.0),
                        p.text_muted,
                    )
                });
                ui.painter().galley(
                    Pos2::new(
                        search_r.right() + 6.0,
                        pill_rect.center().y - hint_galley.size().y * 0.5,
                    ),
                    hint_galley,
                    p.text_muted,
                );
                let key_galley = ui.fonts(|f| {
                    f.layout_no_wrap("Ctrl+K".to_owned(), FontId::monospace(10.0), p.text_disabled)
                });
                ui.painter().galley(
                    Pos2::new(
                        pill_rect.right() - key_galley.size().x - 8.0,
                        pill_rect.center().y - key_galley.size().y * 0.5,
                    ),
                    key_galley,
                    p.text_disabled,
                );
                if pill_resp.clicked() {
                    action = Some(TitleBarAction::OpenPalette);
                }
            }

            // Minimize button
            let min_resp = ui
                .interact(min_rect, Id::new("win_btn_minimize"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Minimize");
            let min_bg = window_btn_bg(p, min_resp.hovered(), min_resp.is_pointer_button_down_on());
            if min_bg != Color32::TRANSPARENT {
                ui.painter().rect_filled(min_rect, CornerRadius::ZERO, min_bg);
            }
            let min_fg = if min_resp.hovered() {
                p.text
            } else {
                p.text_secondary
            };
            let mc = min_rect.center();
            ui.painter().line_segment(
                [Pos2::new(mc.x - 5.0, mc.y), Pos2::new(mc.x + 5.0, mc.y)],
                Stroke::new(1.25_f32, min_fg),
            );
            if min_resp.clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }

            // Maximize / Restore button
            let max_tip = if is_maximized { "Restore" } else { "Maximize" };
            let max_resp = ui
                .interact(max_rect, Id::new("win_btn_maximize"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(max_tip);
            let max_bg = window_btn_bg(p, max_resp.hovered(), max_resp.is_pointer_button_down_on());
            if max_bg != Color32::TRANSPARENT {
                ui.painter().rect_filled(max_rect, CornerRadius::ZERO, max_bg);
            }
            let max_fg = if max_resp.hovered() {
                p.text
            } else {
                p.text_secondary
            };
            let xc = max_rect.center();
            if is_maximized {
                let front = Rect::from_center_size(Pos2::new(xc.x - 1.0, xc.y + 1.0), Vec2::splat(7.5));
                ui.painter().rect_stroke(
                    front,
                    1.0,
                    Stroke::new(1.25_f32, max_fg),
                    StrokeKind::Inside,
                );
                ui.painter().add(Shape::line(
                    vec![
                        Pos2::new(front.left() + 2.0, front.top() - 2.0),
                        Pos2::new(front.right() + 2.0, front.top() - 2.0),
                        Pos2::new(front.right() + 2.0, front.bottom() - 2.0),
                    ],
                    Stroke::new(1.15_f32, max_fg),
                ));
            } else {
                let box_r = Rect::from_center_size(xc, Vec2::splat(9.0));
                ui.painter().rect_stroke(
                    box_r,
                    1.5,
                    Stroke::new(1.25_f32, max_fg),
                    StrokeKind::Inside,
                );
            }
            if max_resp.clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
            }

            // Close button (muted crimson hover)
            let close_resp = ui
                .interact(close_rect, Id::new("win_btn_close"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Close");
            let (close_bg, close_fg) = if close_resp.is_pointer_button_down_on() {
                (Color32::from_rgb(0x96, 0x32, 0x37), Color32::WHITE)
            } else if close_resp.hovered() {
                (Color32::from_rgb(0xb8, 0x42, 0x47), Color32::WHITE)
            } else {
                (Color32::TRANSPARENT, p.text_secondary)
            };
            if close_bg != Color32::TRANSPARENT {
                ui.painter()
                    .rect_filled(close_rect, CornerRadius::ZERO, close_bg);
            }
            let cc = close_rect.center();
            let d = 4.5_f32;
            let close_stroke = Stroke::new(1.35_f32, close_fg);
            ui.painter()
                .line_segment([Pos2::new(cc.x - d, cc.y - d), Pos2::new(cc.x + d, cc.y + d)], close_stroke);
            ui.painter()
                .line_segment([Pos2::new(cc.x + d, cc.y - d), Pos2::new(cc.x - d, cc.y + d)], close_stroke);
            if close_resp.clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        });

    action
}

/// Provide edge & corner resize interactions and a crisp 1px outer frame on borderless windows.
pub fn handle_borderless_resize(ctx: &egui::Context, palette: &ThemePalette, suppress: bool) {
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if is_maximized {
        return;
    }

    let screen = ctx.screen_rect();
    ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("window_border_outline")))
        .rect_stroke(
            screen.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, palette.border),
            StrokeKind::Inside,
        );

    if suppress {
        return;
    }

    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let edge = 5.0_f32;
    let corner = 10.0_f32;
    let in_top_controls =
        pos.y <= screen.top() + TITLE_BAR_HEIGHT && pos.x >= screen.right() - WIN_CONTROLS_WIDTH;
    if in_top_controls {
        return;
    }

    let left = pos.x <= screen.left() + edge;
    let right = pos.x >= screen.right() - edge;
    let top = pos.y <= screen.top() + edge;
    let bottom = pos.y >= screen.bottom() - edge;

    let near_left = pos.x <= screen.left() + corner;
    let near_right = pos.x >= screen.right() - corner;
    let near_top = pos.y <= screen.top() + corner;
    let near_bottom = pos.y >= screen.bottom() - corner;

    let dir = if (left && near_top) || (top && near_left) {
        Some(ResizeDirection::NorthWest)
    } else if (right && near_top) || (top && near_right) {
        Some(ResizeDirection::NorthEast)
    } else if (left && near_bottom) || (bottom && near_left) {
        Some(ResizeDirection::SouthWest)
    } else if (right && near_bottom) || (bottom && near_right) {
        Some(ResizeDirection::SouthEast)
    } else if left {
        Some(ResizeDirection::West)
    } else if right {
        Some(ResizeDirection::East)
    } else if top {
        Some(ResizeDirection::North)
    } else if bottom {
        Some(ResizeDirection::South)
    } else {
        None
    };

    if let Some(d) = dir {
        let cursor = match d {
            ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
            ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
            ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
            ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
}

fn window_btn_bg(palette: &ThemePalette, hovered: bool, down: bool) -> Color32 {
    if down {
        palette.pressed
    } else if hovered {
        palette.hover
    } else {
        Color32::TRANSPARENT
    }
}
