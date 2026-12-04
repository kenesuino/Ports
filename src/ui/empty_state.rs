//! Branded empty state featuring `PORTS.svg` hero emblem and quick-launch workspace cards.

use crate::app_icon::BrandTextures;
use crate::icons::{ButtonStyle, Icon, action_button, keycap, status_pill};
use crate::profiles::WorkspaceProfile;
use crate::theme::{SPACE_1, SPACE_2, SPACE_3, SPACE_4, ThemePalette};
use crate::ui::{EmptyStateAction, REPO_URL};
use eframe::egui::{self, Align, Layout, RichText, Stroke, Vec2};

pub fn render_empty_state(
    ui: &mut egui::Ui,
    palette: &ThemePalette,
    brand: &mut BrandTextures,
    profiles: &[WorkspaceProfile],
    _default_shell: &str,
) -> Option<EmptyStateAction> {
    let mut action = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.vertical_centered(|ui| {
            let top_pad = ((ui.available_height() - 400.0) * 0.30).max(32.0);
            ui.add_space(top_pad);

            // Brand emblem with soft ambient concentric glow
            if let Some(tex) = brand.hero_logo(ui.ctx()) {
                let (glow_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(92.0), egui::Sense::hover());
                let center = glow_rect.center();
                ui.painter()
                    .circle_filled(center, 46.0, palette.text_muted.gamma_multiply(0.05));
                ui.painter()
                    .circle_filled(center, 36.0, palette.text_muted.gamma_multiply(0.09));
                let img_rect = egui::Rect::from_center_size(center, Vec2::splat(72.0));
                egui::Image::new((tex.id(), Vec2::splat(72.0)))
                    .sense(egui::Sense::hover())
                    .paint_at(ui, img_rect);
                ui.add_space(SPACE_2);
            }

            ui.label(
                RichText::new("Ports")
                    .strong()
                    .size(24.0)
                    .color(palette.text),
            );
            ui.add_space(SPACE_1);
            ui.label(
                RichText::new(
                    "Workspace-aware terminals with descendant-tracked localhost port control",
                )
                .size(13.0)
                .color(palette.text_secondary),
            );

            ui.add_space(SPACE_4);

            // Dynamically measured centered CTA row
            let primary_label = "New Terminal";
            let secondary_label = "New Workspace";
            let est_w = (primary_label.len() as f32 * 7.2 + 44.0)
                + (secondary_label.len() as f32 * 7.2 + 44.0)
                + 16.0;
            ui.allocate_ui_with_layout(
                Vec2::new(est_w.min(ui.available_width() - 32.0), 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if action_button(
                        ui,
                        palette,
                        Icon::Terminal,
                        primary_label,
                        ButtonStyle::Primary,
                    )
                    .on_hover_text("Open a new terminal in the selected workspace (Ctrl+Shift+T)")
                    .clicked()
                    {
                        action = Some(EmptyStateAction::NewTerminal);
                    }
                    ui.add_space(SPACE_1);
                    if action_button(
                        ui,
                        palette,
                        Icon::Plus,
                        secondary_label,
                        ButtonStyle::Secondary,
                    )
                    .on_hover_text("Create a reusable multi-terminal workspace profile")
                    .clicked()
                    {
                        action = Some(EmptyStateAction::NewWorkspace);
                    }
                },
            );

            if !profiles.is_empty() {
                ui.add_space(SPACE_4);
                ui.label(
                    RichText::new("QUICK-LAUNCH WORKSPACES")
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.add_space(SPACE_2);

                let card_w = (ui.available_width() - 48.0).clamp(320.0, 500.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(card_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        for profile in profiles.iter().take(6) {
                            let card = egui::Frame::new()
                                .fill(palette.surface)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(10)
                                .inner_margin(12.0)
                                .show(ui, |ui| {
                                    ui.set_width(card_w - 24.0);
                                    egui::Sides::new().show(
                                        ui,
                                        |ui| {
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&profile.name)
                                                            .strong()
                                                            .size(13.5)
                                                            .color(palette.text),
                                                    );
                                                    let term_word = if profile.terminals.len() == 1 {
                                                        "terminal"
                                                    } else {
                                                        "terminals"
                                                    };
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "· {} {term_word}",
                                                            profile.terminals.len()
                                                        ))
                                                        .size(11.5)
                                                        .color(palette.text_muted),
                                                    );
                                                });

                                                // Preview tags for terminals & expected ports
                                                if !profile.terminals.is_empty() {
                                                    ui.add_space(3.0);
                                                    ui.horizontal_wrapped(|ui| {
                                                        for t in profile.terminals.iter().take(3) {
                                                            let preview = if t.expected_ports.is_empty()
                                                            {
                                                                t.name.clone()
                                                            } else {
                                                                format!(
                                                                    "{} :{}",
                                                                    t.name, t.expected_ports[0]
                                                                )
                                                            };
                                                            status_pill(
                                                                ui,
                                                                palette.panel,
                                                                palette.text_secondary,
                                                                palette.divider,
                                                                None,
                                                                &preview,
                                                            );
                                                        }
                                                    });
                                                }
                                            });
                                        },
                                        |ui| {
                                            if action_button(
                                                ui,
                                                palette,
                                                Icon::PlayAll,
                                                "Start",
                                                ButtonStyle::Success,
                                            )
                                            .on_hover_text(format!(
                                                "Start all terminals in {}",
                                                profile.name
                                            ))
                                            .clicked()
                                            {
                                                action = Some(EmptyStateAction::StartWorkspace(
                                                    profile.id.clone(),
                                                ));
                                            }
                                        },
                                    );
                                });
                            let _ = card;
                            ui.add_space(SPACE_2);
                        }
                    },
                );
            }

            ui.add_space(SPACE_3);

            // Keycap shortcut legend
            let footer_w = 430.0_f32.min(ui.available_width() - 32.0);
            ui.allocate_ui_with_layout(
                Vec2::new(footer_w, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    keycap(ui, palette, "Ctrl+K");
                    ui.label(RichText::new("Palette").size(11.0).color(palette.text_muted));
                    ui.add_space(SPACE_1);
                    keycap(ui, palette, "Ctrl+Shift+T");
                    ui.label(
                        RichText::new("Terminal")
                            .size(11.0)
                            .color(palette.text_muted),
                    );
                    ui.add_space(SPACE_1);
                    keycap(ui, palette, "Ctrl+Shift+E");
                    ui.label(RichText::new("Ports").size(11.0).color(palette.text_muted));
                    ui.add_space(SPACE_1);
                    keycap(ui, palette, "Ctrl+/");
                    ui.label(
                        RichText::new("Shortcuts")
                            .size(11.0)
                            .color(palette.text_muted),
                    );
                },
            );
            ui.add_space(SPACE_2);
            if action_button(ui, palette, Icon::ExternalLink, REPO_URL, ButtonStyle::Ghost)
                .on_hover_text("Open GitHub repository in browser")
                .clicked()
            {
                action = Some(EmptyStateAction::OpenRepo);
            }
            ui.add_space(SPACE_3);
        });
    });

    action
}
