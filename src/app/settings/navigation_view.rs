//! Shared section presentation and settings navigation.

use super::search::{Setting, SettingsSearch};
use crate::app::prelude::*;

pub(in crate::app) struct SettingsSectionPresentation {
    pub(in crate::app) title: SharedString,
    navigation_id: &'static str,
    icon: AppIcon,
}

impl SettingsSection {
    pub(super) fn title_in(self, locale: &str) -> SharedString {
        match self {
            Self::Sources => t!("Music sources", locale = locale),
            Self::Proxies => t!("Proxies", locale = locale),
            Self::Playback => t!("Playback", locale = locale),
            Self::Desktop => t!("Desktop", locale = locale),
            Self::Lyrics => t!("Lyrics", locale = locale),
            Self::Appearance => t!("Appearance", locale = locale),
            Self::Shortcuts => t!("Shortcuts", locale = locale),
            Self::Logs => t!("Logs", locale = locale),
        }
        .into()
    }

    pub(in crate::app) fn presentation(self) -> SettingsSectionPresentation {
        let (navigation_id, icon) = match self {
            Self::Sources => ("settings-nav-sources", AppIcon::Server),
            Self::Proxies => ("settings-nav-proxies", AppIcon::Globe),
            Self::Playback => ("settings-nav-playback", AppIcon::VolumeHigh),
            Self::Desktop => ("settings-nav-desktop", AppIcon::MiniPlayer),
            Self::Lyrics => ("settings-nav-lyrics", AppIcon::Translation),
            Self::Appearance => ("settings-nav-appearance", AppIcon::Eye),
            Self::Shortcuts => ("settings-nav-shortcuts", AppIcon::Keyboard),
            Self::Logs => ("settings-nav-logs", AppIcon::Queue),
        };
        SettingsSectionPresentation {
            title: self.title_in(&rust_i18n::locale()),
            navigation_id,
            icon,
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn sync_settings_search(&mut self, cx: &mut Context<Self>) {
        if !self.state.settings.open {
            return;
        }
        let query = self.settings_search_input.read(cx).value();
        let section = self.state.settings.section;
        if let Some((target, offset)) =
            self.state
                .settings
                .search
                .update(&query, section, self.settings_scroll.offset().y)
        {
            if target != section {
                self.activate_settings_section(target);
            }
            if !self.state.settings.search.active() {
                self.settings_scroll.set_offset(point(px(0.), offset));
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn reveal_setting(&mut self, target: Setting, cx: &mut Context<Self>) {
        if !self.state.settings.open || !self.state.settings.search.select(target) {
            return;
        }
        if target.section() != self.state.settings.section {
            self.activate_settings_section(target.section());
        }
        cx.notify();
    }

    pub(in crate::app) fn select_settings_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.activate_settings_section(section);
        self.clear_settings_search(window, cx);
        cx.notify();
    }

    fn activate_settings_section(&mut self, section: SettingsSection) {
        if section != self.state.settings.section {
            self.state.settings.bilibili_login.cancel();
        }
        self.cancel_shortcut_recording();
        self.state.settings.section = section;
        if section == SettingsSection::Logs {
            self.logs.refresh();
        }
        self.settings_scroll.set_offset(Default::default());
    }

    pub(in crate::app) fn clear_settings_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.settings.search.reset();
        if !self.settings_search_input.read(cx).value().is_empty() {
            self.settings_search_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn settings_navigation_button(
        &self,
        section: SettingsSection,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let presentation = section.presentation();
        let label = presentation.title;
        let selected = self.state.settings.section == section;
        let p = palette(cx);

        let button = Button::new(presentation.navigation_id)
            .w_full()
            .h(px(36.0))
            .when(!compact, |this| this.justify_start())
            .accessibility_label(label.clone())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap_2p5()
                    .when(!compact, |this| this.justify_start())
                    .child(
                        div().w(px(18.0)).flex_none().flex().justify_center().child(
                            Icon::new(presentation.icon)
                                .with_size(px(15.0))
                                .text_color(if selected { p.brand } else { p.text_muted }),
                        ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .text_sm()
                            .when(selected, |this| this.font_weight(FontWeight::MEDIUM))
                            .truncate()
                            .child(label),
                    ),
            )
            .custom(soft_toggle_style(selected, cx))
            .selected(selected)
            .rounded(px(tokens::radius::ROW))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_settings_section(section, window, cx);
            }));

        if compact {
            div()
                .flex_none()
                .min_w(px(116.0))
                .child(button)
                .into_any_element()
        } else {
            div()
                .relative()
                .w_full()
                .child(button)
                .when(selected, |row| {
                    row.child(
                        div()
                            .absolute()
                            .left(px(3.0))
                            .w(px(3.0))
                            .rounded_full()
                            .bg(p.brand)
                            .with_animation(
                                SharedString::from(format!(
                                    "settings-indicator-{}",
                                    presentation.navigation_id
                                )),
                                Animation::new(motion::FAST).with_easing(ease_out_quint()),
                                |bar, delta| {
                                    let inset = motion::lerp(18.0, 9.0, delta);
                                    bar.top(px(inset)).bottom(px(inset)).opacity(delta)
                                },
                            ),
                    )
                })
                .into_any_element()
        }
    }

    pub(in crate::app) fn render_settings_navigation(
        &self,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let search = &self.state.settings.search;
        if search.active() {
            return search_results(search, compact, Self::reveal_setting, cx);
        }
        if compact {
            let buttons = SettingsSection::ALL
                .into_iter()
                .map(|section| self.settings_navigation_button(section, true, cx))
                .collect::<Vec<_>>();
            return h_flex()
                .id("settings-nav-scroll")
                .w_full()
                .overflow_x_scroll()
                .flex_none()
                .gap_1()
                .p_2()
                .children(buttons)
                .into_any_element();
        }

        let divider = |cx: &App| {
            div()
                .w_full()
                .my_1p5()
                .px_2()
                .child(div().w_full().h(px(1.0)).bg(tokens::subtle_border(cx)))
        };

        let groups: [&[SettingsSection]; 3] = [
            &[SettingsSection::Sources, SettingsSection::Proxies],
            &[
                SettingsSection::Playback,
                SettingsSection::Lyrics,
                SettingsSection::Desktop,
                SettingsSection::Appearance,
            ],
            &[SettingsSection::Shortcuts, SettingsSection::Logs],
        ];

        let mut rail = v_flex().w_full().flex_none().gap_0p5().px_3().pb_4();
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                rail = rail.child(divider(cx));
            }
            for &section in *group {
                rail = rail.child(self.settings_navigation_button(section, false, cx));
            }
        }
        rail.into_any_element()
    }
}

/// The search rail replaces the category list only while there is a query.
/// Its own scroll handle must not move the selected preference or the library.
pub(super) fn search_results<V: 'static>(
    search: &SettingsSearch,
    compact: bool,
    choose: fn(&mut V, Setting, &mut Context<V>),
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    let p = palette(cx);
    if search.results.is_empty() {
        return div()
            .debug_selector(|| "settings-no-results".into())
            .px_4()
            .py_3()
            .text_xs()
            .text_color(p.text_muted)
            .child(t!("No settings match your search."))
            .into_any_element();
    }
    let locale = rust_i18n::locale();
    let buttons = search.results.iter().copied().map(|target| {
        let selected = search.selected == Some(target);
        let title = target.label(&locale);
        let section: SharedString = match target {
            Setting::Shortcut(_, true) => t!("Global shortcuts").into(),
            Setting::Shortcut(_, false) => t!("App shortcuts").into(),
            _ => target.section().title_in(&locale),
        };
        let label = if matches!(target, Setting::Section(_)) {
            title.clone()
        } else {
            format!("{section} · {title}").into()
        };
        Button::new(SharedString::from(format!("settings-hit-{target:?}")))
            .debug_selector(move || format!("settings-hit-{target:?}"))
            .flex_none()
            .h(px(48.))
            .when(compact, |this| this.w(px(168.)))
            .when(!compact, |this| this.w_full())
            .custom(soft_toggle_style(selected, cx))
            .selected(selected)
            .rounded(px(tokens::radius::ROW))
            .px_2()
            .justify_start()
            .cursor_pointer()
            .accessibility_label(label.clone())
            .tooltip(label)
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(tokens::META))
                            .text_color(if selected { p.brand } else { p.text })
                            .child(title),
                    )
                    .when(!matches!(target, Setting::Section(_)), |column| {
                        column.child(
                            div()
                                .truncate()
                                .text_size(px(tokens::CAPTION))
                                .text_color(p.text_secondary)
                                .child(section),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| choose(this, target, cx)))
    });
    if compact {
        h_flex()
            .id("settings-hits-compact")
            .w_full()
            .flex_none()
            .overflow_x_scroll()
            .track_scroll(&search.rail)
            .gap_1()
            .p_2()
            .children(buttons)
            .into_any_element()
    } else {
        v_flex()
            .id("settings-hits")
            .size_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&search.rail)
            .vertical_scrollbar(&search.rail)
            .gap_1()
            .px_3()
            .pb_3()
            .children(buttons)
            .into_any_element()
    }
}
