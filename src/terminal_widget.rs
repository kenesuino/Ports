//! Pure Rust egui terminal canvas backed by `vt100::Parser`.

use crate::session_manager::TerminalSession;
use crate::theme::ThemePalette;
use eframe::egui::{
    self, Color32, FontFamily, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke, TextFormat,
    Vec2, text::LayoutJob,
};

fn color_from_vt(c: vt100::Color, default: Color32, ansi_16: &[Color32; 16]) -> Color32 {
    match c {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) if i < 16 => ansi_16[i as usize],
        vt100::Color::Idx(i) if i < 232 => {
            let n = i - 16;
            let r = (n / 36) % 6;
            let g = (n / 6) % 6;
            let b = n % 6;
            let scale = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color32::from_rgb(scale(r), scale(g), scale(b))
        }
        vt100::Color::Idx(i) => {
            let v = 8 + (i - 232) * 10;
            Color32::from_rgb(v, v, v)
        }
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

fn key_to_vt_sequence(key: Key, mods: Modifiers) -> Option<String> {
    if mods.ctrl && !mods.alt && !mods.shift {
        let ctrl_byte: Option<u8> = match key {
            Key::A => Some(1),
            Key::B => Some(2),
            Key::C => Some(3),
            Key::D => Some(4),
            Key::E => Some(5),
            Key::F => None, // reserved for buffer search
            Key::G => Some(7),
            Key::H => Some(8),
            Key::I => Some(9),
            Key::J => Some(10),
            Key::K => None, // reserved for command palette
            Key::L => Some(12),
            Key::M => Some(13),
            Key::N => Some(14),
            Key::O => Some(15),
            Key::P => Some(16),
            Key::Q => Some(17),
            Key::R => Some(18),
            Key::S => Some(19),
            Key::T => Some(20),
            Key::U => Some(21),
            Key::V => Some(22),
            Key::W => None, // reserved for tab close
            Key::X => Some(24),
            Key::Y => Some(25),
            Key::Z => Some(26),
            _ => None,
        };
        if let Some(b) = ctrl_byte {
            return Some((b as char).to_string());
        }
    }

    let s = if mods.ctrl {
        return None;
    } else {
        match key {
            Key::Enter => "\r",
            Key::Backspace => "\x7f",
            Key::Tab => {
                if mods.shift {
                    "\x1b[Z"
                } else {
                    "\t"
                }
            }
            Key::Escape => "\x1b",
            Key::ArrowUp => "\x1b[A",
            Key::ArrowDown => "\x1b[B",
            Key::ArrowRight => "\x1b[C",
            Key::ArrowLeft => "\x1b[D",
            Key::Home => "\x1b[H",
            Key::End => "\x1b[F",
            Key::PageUp => "\x1b[5~",
            Key::PageDown => "\x1b[6~",
            Key::Insert => "\x1b[2~",
            Key::Delete => "\x1b[3~",
            Key::F1 => "\x1bOP",
            Key::F2 => "\x1bOQ",
            Key::F3 => "\x1bOR",
            Key::F4 => "\x1bOS",
            Key::F5 => "\x1b[15~",
            Key::F6 => "\x1b[17~",
            Key::F7 => "\x1b[18~",
            Key::F8 => "\x1b[19~",
            Key::F9 => "\x1b[20~",
            Key::F10 => "\x1b[21~",
            Key::F11 => "\x1b[23~",
            Key::F12 => "\x1b[24~",
            _ => return None,
        }
    };
    Some(s.to_owned())
}

pub fn render_terminal(
    ui: &mut egui::Ui,
    session: &mut TerminalSession,
    font_size: u16,
    search_needle: &str,
    suppress_keyboard: bool,
    request_focus: bool,
    palette: &ThemePalette,
) -> bool {
    let available = ui.available_size();
    let desired = Vec2::new(available.x.max(120.0), available.y.max(80.0));
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());

    if response.clicked() || (request_focus && !suppress_keyboard) {
        response.request_focus();
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, palette.terminal_bg);

    let pad = 8.0_f32;
    let inner = rect.shrink(pad);
    let font_id = FontId::new(font_size as f32, FontFamily::Monospace);

    let (char_w, row_h) = ui.fonts(|f| {
        let w = f.glyph_width(&font_id, 'M').max(6.0);
        let h = f.row_height(&font_id).max(12.0);
        (w, h)
    });

    let cols = ((inner.width() / char_w).floor() as u16).max(10);
    let rows = ((inner.height() / row_h).floor() as u16).max(4);

    // Never resize ConPTY to bogus tiny dimensions during window minimize, tray hide,
    // or transient panel collapse frames (which would hard-wrap CLI output at ~14 cols).
    let is_minimized = ui.ctx().input(|i| i.viewport().minimized.unwrap_or(false));
    let can_resize_pty =
        !is_minimized && inner.width() >= 200.0 && inner.height() >= 60.0 && cols >= 30 && rows >= 6;
    let mut need_resize = false;
    if can_resize_pty && let Ok(vt) = session.parser.lock() {
        let (cur_rows, cur_cols) = vt.screen().size();
        if cur_cols != cols || cur_rows != rows {
            need_resize = true;
        }
    }
    if need_resize {
        session.resize(cols, rows);
    }

    // Handle scroll wheel over terminal canvas.
    if response.hovered() {
        let scroll_delta = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_delta.abs() > 1.0 {
            let lines = (scroll_delta / row_h).round() as isize;
            if lines != 0 {
                if lines > 0 {
                    session.scroll_offset = session
                        .scroll_offset
                        .saturating_add(lines as usize)
                        .min(session.scrollback_lines);
                } else {
                    session.scroll_offset = session
                        .scroll_offset
                        .saturating_sub((-lines) as usize);
                }
                if let Ok(mut vt) = session.parser.lock() {
                    vt.set_scrollback(session.scroll_offset);
                    session.scroll_offset = vt.screen().scrollback();
                }
            }
        }
    }

    // Keyboard & paste input when focused and no modal is open.
    if response.has_focus() && !suppress_keyboard {
        let mut to_send = String::new();
        let mut copy_screen = false;

        ui.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Text(t) => {
                        // Allow AltGr (Ctrl+Alt on Windows) text events while ignoring plain Ctrl shortcuts.
                        if (!i.modifiers.ctrl || i.modifiers.alt) && !i.modifiers.mac_cmd {
                            to_send.push_str(t);
                        }
                    }
                    egui::Event::Paste(p) => {
                        to_send.push_str(p);
                    }
                    egui::Event::Copy => {
                        if i.modifiers.shift {
                            copy_screen = true;
                        } else {
                            to_send.push('\x03');
                        }
                    }
                    egui::Event::Cut => {
                        to_send.push('\x18');
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        if modifiers.ctrl && modifiers.shift && *key == Key::C {
                            copy_screen = true;
                        } else if modifiers.ctrl && modifiers.shift && *key == Key::V {
                            // Handled by Paste event or clipboard fallback.
                        } else if let Some(seq) = key_to_vt_sequence(*key, *modifiers) {
                            to_send.push_str(&seq);
                        }
                    }
                    _ => {}
                }
            }
        });

        if copy_screen
            && let Ok(vt) = session.parser.lock()
        {
            let contents = vt.screen().contents();
            ui.ctx().copy_text(contents);
        }

        if !to_send.is_empty() {
            if session.scroll_offset != 0 {
                session.scroll_offset = 0;
                if let Ok(mut vt) = session.parser.lock() {
                    vt.set_scrollback(0);
                }
            }
            session.write_input(&to_send);
        }
    }

    let needle_lower = if search_needle.is_empty() {
        None
    } else {
        Some(search_needle.to_lowercase())
    };

    // Draw visible rows from vt100 screen.
    if let Ok(vt) = session.parser.lock() {
        let screen = vt.screen();
        let (s_rows, s_cols) = screen.size();
        let (cur_row, cur_col) = screen.cursor_position();
        let show_cursor = !screen.hide_cursor() && screen.scrollback() == 0;

        for r in 0..s_rows {
            let y = inner.min.y + (r as f32) * row_h;
            if y + row_h > rect.max.y {
                break;
            }

            let mut row_chars = String::with_capacity(s_cols as usize);
            let mut job = LayoutJob::default();
            let mut run_text = String::new();
            let mut run_fg = palette.terminal_fg;
            let mut run_bold = false;

            for c in 0..s_cols {
                let Some(cell) = screen.cell(r, c) else {
                    row_chars.push(' ');
                    continue;
                };
                let ch_str = if cell.has_contents() {
                    cell.contents()
                } else {
                    " ".to_owned()
                };
                row_chars.push_str(&ch_str);

                let mut fg = color_from_vt(cell.fgcolor(), palette.terminal_fg, &palette.ansi_16);
                let mut bg = color_from_vt(cell.bgcolor(), palette.terminal_bg, &palette.ansi_16);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }

                if bg != palette.terminal_bg {
                    let cell_rect = Rect::from_min_size(
                        Pos2::new(inner.min.x + (c as f32) * char_w, y),
                        Vec2::new(char_w.ceil(), row_h),
                    );
                    painter.rect_filled(cell_rect, 0.0, bg);
                }

                if run_text.is_empty() {
                    run_fg = fg;
                    run_bold = cell.bold();
                } else if run_fg != fg || run_bold != cell.bold() {
                    job.append(
                        &run_text,
                        0.0,
                        TextFormat {
                            font_id: font_id.clone(),
                            color: run_fg,
                            ..Default::default()
                        },
                    );
                    run_text.clear();
                    run_fg = fg;
                    run_bold = cell.bold();
                }
                run_text.push_str(&ch_str);
            }

            if !run_text.is_empty() {
                job.append(
                    &run_text,
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: run_fg,
                        ..Default::default()
                    },
                );
            }

            // Highlight search matches in this row.
            if let Some(ref needle) = needle_lower {
                let row_lower = row_chars.to_lowercase();
                let mut offset = 0;
                while let Some(pos) = row_lower[offset..].find(needle) {
                    let byte_idx = offset + pos;
                    let char_idx = row_lower[..byte_idx].chars().count();
                    let char_len = needle.chars().count();
                    let m_rect = Rect::from_min_size(
                        Pos2::new(inner.min.x + (char_idx as f32) * char_w, y),
                        Vec2::new((char_len as f32) * char_w, row_h),
                    );
                    painter.rect_filled(m_rect, 2.0, palette.search_highlight);
                    offset = byte_idx + needle.len().max(1);
                }
            }

            let galley = ui.fonts(|f| f.layout_job(job));
            painter.galley(Pos2::new(inner.min.x, y), galley, palette.terminal_fg);

            if show_cursor && r == cur_row && s_cols > 0 {
                let clamped_col = cur_col.min(s_cols.saturating_sub(1));
                let cx = inner.min.x + (clamped_col as f32) * char_w;
                let bar_rect = Rect::from_min_size(Pos2::new(cx, y + 1.0), Vec2::new(2.0, (row_h - 2.0).max(4.0)));
                if response.has_focus() {
                    let t = ui.input(|i| i.time);
                    let blink_on = ((t / 0.53).floor() as u64).is_multiple_of(2);
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(260));
                    if blink_on {
                        painter.rect_filled(bar_rect, 0.5, palette.cursor_fill);
                    }
                } else {
                    painter.rect_filled(bar_rect, 0.5, palette.text_muted);
                }
            }
        }

        if screen.scrollback() > 0 {
            let badge_pos = Pos2::new(rect.max.x - 126.0, rect.min.y + 8.0);
            let badge_rect = Rect::from_min_size(badge_pos, Vec2::new(116.0, 22.0));
            let badge_resp = ui
                .interact(
                    badge_rect,
                    egui::Id::new(("term_scrollback_badge", &session.id)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Scrolled up — click to jump to live bottom");
            painter.rect_filled(
                badge_rect,
                4.0,
                if badge_resp.hovered() {
                    palette.hover
                } else {
                    palette.waiting_bg
                },
            );
            painter.rect_stroke(
                badge_rect,
                4.0,
                Stroke::new(1.0_f32, palette.waiting_border),
                egui::StrokeKind::Inside,
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("Scrollback +{}", screen.scrollback()),
                FontId::proportional(11.0),
                palette.waiting,
            );
            if badge_resp.clicked() {
                drop(vt);
                session.scroll_offset = 0;
                if let Ok(mut vt_mut) = session.parser.lock() {
                    vt_mut.set_scrollback(0);
                }
            }
        }
    }

    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(0.5),
            0.0,
            Stroke::new(1.0_f32, palette.accent.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
    }

    response.has_focus()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_tab_is_not_sent_to_pty() {
        assert_eq!(key_to_vt_sequence(Key::Tab, Modifiers::CTRL), None);
        assert_eq!(
            key_to_vt_sequence(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT),
            None
        );
        assert_eq!(
            key_to_vt_sequence(Key::Tab, Modifiers::NONE),
            Some("\t".to_owned())
        );
        assert_eq!(
            key_to_vt_sequence(Key::Tab, Modifiers::SHIFT),
            Some("\x1b[Z".to_owned())
        );
    }
}
