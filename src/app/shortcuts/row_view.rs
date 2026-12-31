//! Shared binding controls and feedback for app and global shortcut rows.

use super::bindings::{shortcut_display, shortcut_label};
use crate::app::prelude::*;
use crate::app::settings::components::{settings_card, settings_divider};
use crate::app::settings::search::{Searchable, Setting};

impl NavidromeApp {
    pub(in crate::app) fn render_shortcut_rows(
        &self,
        actions: &[ShortcutAction],
        global: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let mut card = settings_card(cx);
        for (index, action) in actions.iter().enumerate() {
            if index > 0 {
                card = card.child(settings_divider(cx));
            }
            card = card.child(self.render_shortcut_row(*action, global, cx).searchable(
                Setting::Shortcut(*action, global),
                self,
                cx,
            ));
        }
        card.into_any_element()
    }

    fn render_shortcut_row(
        &self,
        action: ShortcutAction,
        global: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let recording = self.state.settings.is_recording(action, global);
        let (binding, default, conflict) = if global {
            (
                self.config.global_shortcuts.binding(action),
                action
                    .default_global_binding()
                    .expect("global shortcut actions have defaults"),
                self.state.settings.global_shortcut_conflict,
            )
        } else {
            (
                self.config.shortcuts.binding(action),
                action.default_binding(),
                self.state.settings.shortcut_conflict,
            )
        };
        let is_default = binding == default;
        let conflict = conflict
            .filter(|(target, _)| *target == action)
            .map(|(_, existing)| existing);
        let validation = self
            .state
            .settings
            .global_shortcut_validation
            .filter(|(target, _)| global && *target == action)
            .map(|(_, error)| error);
        let registration_failed = global
            && self
                .state
                .settings
                .global_shortcut_failures
                .contains(&action);
        let prefix = if global { "global-" } else { "" };
        let unsupported = global && !cfg!(target_os = "windows");

        v_flex()
            .w_full()
            .px_4()
            .py_2p5()
            .gap_1()
            .when(recording, |row| {
                row.bg(p.brand_soft.opacity(if dark { 0.65 } else { 0.72 }))
            })
            .when(!recording && !unsupported, |row| {
                row.hover(|row| row.bg(p.sunken.opacity(0.55)))
            })
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .text_color(if unsupported { p.text_muted } else { p.text })
                            .child(shortcut_label(action)),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .items_center()
                            .child(
                                surface_button(SharedString::from(format!(
                                    "{prefix}shortcut-binding-{action:?}"
                                )))
                                .w(px(184.0))
                                .compact_action()
                                .font_family(cx.theme().mono_font_family.clone())
                                .label(if recording {
                                    t!("Press shortcut…").to_string()
                                } else {
                                    shortcut_display(binding)
                                })
                                .when(recording, |this| {
                                    this.custom(soft_toggle_style(true, cx))
                                        .selected(true)
                                        .border_1()
                                        .border_color(p.brand)
                                })
                                .disabled(unsupported)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        if this.state.settings.is_recording(action, global) {
                                            this.cancel_shortcut_recording();
                                        } else {
                                            this.start_shortcut_recording(action, global);
                                        }
                                        window.blur(cx);
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                icon_button(
                                    SharedString::from(format!(
                                        "{prefix}shortcut-reset-{action:?}"
                                    )),
                                    KitIcon::Undo2,
                                    t!("Restore default"),
                                    tokens::ICON_BUTTON_SM,
                                )
                                .disabled(unsupported || is_default)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if global {
                                            this.reset_global_shortcut(action, cx);
                                        } else {
                                            this.reset_shortcut(action, cx);
                                        }
                                    },
                                )),
                            ),
                    ),
            )
            .when_some(conflict, |row, existing| {
                row.child(div().text_xs().text_color(cx.theme().danger).child(t!(
                    "Already assigned to %{action}",
                    action = shortcut_label(existing)
                )))
            })
            .when_some(validation, |row, error| {
                row.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(match error {
                            GlobalShortcutValidationError::UnsafeModifiers => {
                                t!("Use the Windows key or at least two modifier keys.")
                            }
                            GlobalShortcutValidationError::UnsupportedKey => {
                                t!("That key cannot be used as a global shortcut.")
                            }
                        }),
                )
            })
            .when(registration_failed, |row| {
                row.child(div().text_xs().text_color(cx.theme().danger).child(t!(
                    "Could not register this shortcut. It may already be used by another app."
                )))
            })
            .into_any_element()
    }
}
