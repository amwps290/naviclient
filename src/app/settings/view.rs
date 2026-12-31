//! Settings page header and selected-section composition.

use crate::app::prelude::*;
use crate::app::settings::search::{Searchable, Setting};

impl NavidromeApp {
    pub(in crate::app) fn render_settings(
        &self,
        compact: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let section = self.state.settings.section;
        let presentation = section.presentation();
        let p = palette(cx);
        let dark = cx.theme().is_dark();
        let content = match section {
            SettingsSection::Sources => vec![self.render_source_settings(cx)],
            SettingsSection::Proxies => vec![self.render_proxy_settings(cx)],
            SettingsSection::Playback => self.render_playback_settings(cx),
            SettingsSection::Lyrics => vec![self.render_lyrics_settings(cx)],
            SettingsSection::Desktop => vec![
                self.render_desktop_settings(cx),
                self.render_backup_settings_group(cx),
            ],
            SettingsSection::Appearance => self.render_appearance_settings(cx),
            SettingsSection::Shortcuts => vec![self.render_shortcut_settings(cx)],
            SettingsSection::Logs => vec![self.render_log_settings(cx)],
        };
        let header_action: Option<gpui_kit::AnyElement> = match section {
            SettingsSection::Sources => Some(self.render_add_source_icon_button(cx)),
            SettingsSection::Proxies => Some(self.render_add_proxy_icon_button(cx)),
            _ => None,
        };
        let header = match (section, self.state.settings.search.selected) {
            (SettingsSection::Sources, Some(Setting::AddSource)) => Setting::AddSource,
            (SettingsSection::Proxies, Some(Setting::AddProxy)) => Setting::AddProxy,
            _ => Setting::Section(section),
        };
        v_flex()
            .w_full()
            .max_w(px(760.0))
            .when(!compact, |this| this.pr_10())
            .gap_5()
            .pb_4()
            .child(
                h_flex()
                    .w_full()
                    .pb_3()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .border_b_1()
                    .border_color(if dark {
                        hsla(0.0, 0.0, 1.0, 0.07)
                    } else {
                        p.border.opacity(0.65)
                    })
                    .child(serif_heading(presentation.title, 22.0, cx))
                    .when_some(header_action, |row, action| row.child(action))
                    .into_any_element()
                    .searchable(header, self, cx),
            )
            .children(content)
            .into_any_element()
    }
}
