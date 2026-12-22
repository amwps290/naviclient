//! Shared section presentation and settings navigation.

use crate::app::prelude::*;

pub(in crate::app) struct SettingsSectionPresentation {
    pub(in crate::app) title: SharedString,
    navigation_id: &'static str,
    icon: AppIcon,
}

impl SettingsSection {
    pub(in crate::app) fn matches_query(self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let title = self.presentation().title.to_lowercase();
        let keywords = match self {
            Self::Sources => "music sources servers navidrome bilibili webdav local folders 音乐源 服务器 本地 文件夹",
            Self::Proxies => "proxies proxy network route 代理 网络",
            Self::Playback => "playback audio cache streaming output equalizer normalization volume 播放 音频 缓存 输出 均衡器 音量",
            Self::Lyrics => "lyrics translation online lrclib kugou netease overlay 歌词 翻译 在线 桌面歌词",
            Self::Desktop => "desktop notifications close minimizes tray backup restore 桌面 通知 托盘 备份 恢复",
            Self::Appearance => "appearance theme language motion reduce motion 外观 主题 语言 动效",
            Self::Shortcuts => "shortcuts keyboard global hotkeys 快捷键 键盘 全局",
            Self::Logs => "logs diagnostics debug 日志 诊断",
        };
        title.contains(&query)
            || self.presentation().navigation_id.contains(&query)
            || keywords.contains(&query)
    }

    pub(in crate::app) fn presentation(self) -> SettingsSectionPresentation {
        let (title, navigation_id, icon) = match self {
            Self::Sources => (t!("Music sources"), "settings-nav-sources", AppIcon::Server),
            Self::Proxies => (t!("Proxies"), "settings-nav-proxies", AppIcon::Globe),
            Self::Playback => (t!("Playback"), "settings-nav-playback", AppIcon::VolumeHigh),
            Self::Desktop => (t!("Desktop"), "settings-nav-desktop", AppIcon::MiniPlayer),
            Self::Lyrics => (t!("Lyrics"), "settings-nav-lyrics", AppIcon::Translation),
            Self::Appearance => (t!("Appearance"), "settings-nav-appearance", AppIcon::Eye),
            Self::Shortcuts => (t!("Shortcuts"), "settings-nav-shortcuts", AppIcon::Keyboard),
            Self::Logs => (t!("Logs"), "settings-nav-logs", AppIcon::Queue),
        };
        SettingsSectionPresentation {
            title: title.into(),
            navigation_id,
            icon,
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn sync_settings_search(&mut self, cx: &mut Context<Self>) {
        let query = self
            .settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        if query.is_empty() {
            cx.notify();
            return;
        }
        let Some(section) = SettingsSection::ALL
            .into_iter()
            .find(|section| section.matches_query(&query))
        else {
            cx.notify();
            return;
        };
        if section != self.state.settings.section {
            self.cancel_shortcut_recording();
            if section == SettingsSection::Logs {
                self.logs.refresh();
            }
            self.state.settings.section = section;
            self.settings_scroll.scroll_to_top_of_item(0);
        }
        cx.notify();
    }

    fn clear_settings_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                if section != this.state.settings.section {
                    this.state.settings.bilibili_login.cancel();
                }
                this.cancel_shortcut_recording();
                this.state.settings.section = section;
                if section == SettingsSection::Logs {
                    this.logs.refresh();
                }
                this.settings_scroll.scroll_to_top_of_item(0);
                this.clear_settings_search(window, cx);
                cx.notify();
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
        let query = self
            .settings_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let visible_sections: Vec<_> = SettingsSection::ALL
            .into_iter()
            .filter(|section| section.matches_query(&query))
            .collect();
        if visible_sections.is_empty() {
            let p = palette(cx);
            return div()
                .px_4()
                .py_3()
                .text_xs()
                .text_color(p.text_muted)
                .child(t!("No settings match your search."))
                .into_any_element();
        }

        if compact {
            let buttons = visible_sections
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

        let p = palette(cx);
        let divider = |cx: &App| {
            let dark = cx.theme().is_dark();
            div()
                .w_full()
                .my_1p5()
                .px_2()
                .child(div().w_full().h(px(1.0)).bg(if dark {
                    hsla(0.0, 0.0, 1.0, 0.06)
                } else {
                    p.border.opacity(0.65)
                }))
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
        let mut visible_groups = 0usize;
        for group in groups {
            let sections: Vec<_> = group
                .iter()
                .copied()
                .filter(|section| section.matches_query(&query))
                .collect();
            if sections.is_empty() {
                continue;
            }
            if visible_groups > 0 {
                rail = rail.child(divider(cx));
            }
            visible_groups += 1;
            for section in sections {
                rail = rail.child(self.settings_navigation_button(section, false, cx));
            }
        }
        rail.into_any_element()
    }
}
