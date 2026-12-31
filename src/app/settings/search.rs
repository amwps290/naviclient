//! Stable setting targets, independent of translated labels and card layout.

use crate::app::prelude::*;
use crate::app::shortcuts::bindings::shortcut_label_in;
use std::{cell::Cell, rc::Rc, sync::OnceLock};
use unicode_normalization::UnicodeNormalization;

// Only public control labels and aliases go in this index. Never index the
// values of a setting (local paths, server addresses, account names, etc.).
macro_rules! settings_catalog {
    ($($id:ident: $section:ident, $key:literal, $aliases:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::app) enum Setting {
            Section(SettingsSection),
            Shortcut(ShortcutAction, bool),
            $($id,)*
        }

        impl Setting {
            const ROWS: &'static [Self] = &[$(Self::$id,)*];

            pub(super) fn section(self) -> SettingsSection {
                match self {
                    Self::Section(section) => section,
                    Self::Shortcut(..) => SettingsSection::Shortcuts,
                    $(Self::$id => SettingsSection::$section,)*
                }
            }

            pub(super) fn label(self, locale: &str) -> SharedString {
                match self {
                    Self::Section(section) => section.title_in(locale),
                    Self::Shortcut(action, _) => shortcut_label_in(action, locale).into(),
                    $(Self::$id => t!($key, locale = locale).into(),)*
                }
            }

            fn aliases(self) -> &'static str {
                match self {
                    Self::Section(section) => match section {
                        SettingsSection::Playback => "equalizer|均衡器",
                        SettingsSection::Shortcuts => "keyboard|hotkeys|键盘|鍵盤",
                        SettingsSection::Logs => "diagnostics|debug|诊断|診斷",
                        _ => "",
                    },
                    Self::Shortcut(..) => "",
                    $(Self::$id => $aliases,)*
                }
            }
        }
    };
}

settings_catalog! {
    AddSource: Sources, "Add music source", "servers|navidrome|bilibili|webdav|local folders|音乐源|服务器|伺服器|本地文件夹|本機資料夾|哔哩哔哩|嗶哩嗶哩";
    AddProxy: Proxies, "Add proxy", "network|route|网络|網路|代理|socks5|http";
    Normalization: Playback, "Volume normalization", "ReplayGain|loudness|响度|響度|音量归一化|音量正規化|音量均衡";
    Quality: Playback, "Streaming quality", "transcoding|bitrate|转码|轉碼|码率|位元率";
    CacheLimit: Playback, "Audio cache size limit", "cache limit|缓存大小|快取大小";
    CacheFolder: Playback, "Audio cache folder", "cache usage|缓存目录|快取目錄|清除音频缓存|清除音訊快取|清除封面缓存|清除封面快取";
    Downloads: Playback, "Offline downloads", "清除离线文件|清除離線檔案";
    OfflineSync: Playback, "Offline sync", "unsaved offline changes|unconfirmed plays|resend|重发|重送|未确认播放|未確認播放";
    Output: Playback, "Audio output", "output device|refresh devices|扬声器|喇叭|输出设备|輸出裝置|音频设备|音訊裝置";
    Disconnect: Playback, "Pause when output device disconnects", "headset|dac|耳机|耳機|断开|中斷";
    WordTiming: Lyrics, "Word-by-word lyrics", "karaoke|逐字|卡拉OK";
    Translation: Lyrics, "Show translation", "歌词翻译|歌詞翻譯|翻译|翻譯";
    Overlay: Lyrics, "Desktop lyrics window", "desktop overlay lyrics|桌面歌词|桌面歌詞|悬浮歌词|浮動歌詞";
    TwoLines: Lyrics, "Two-line display", "双行|雙行";
    ClickThrough: Lyrics, "Lock click-through", "鼠标穿透|滑鼠穿透";
    FontSize: Lyrics, "Overlay font size", "lyrics font|歌词字号|歌詞字級|字体大小|字體大小";
    OnlineLyrics: Lyrics, "Online lyrics", "在线歌词|線上歌詞";
    Policy: Lyrics, "Loading policy", "manual search|手动搜索|手動搜尋";
    LyricsConnection: Lyrics, "Connection", "lyrics proxy|歌词代理|歌詞代理";
    Lrclib: Lyrics, "LRCLIB", "lrc";
    Kugou: Lyrics, "Kugou", "酷狗";
    Netease: Lyrics, "NetEase Cloud Music", "网易云|網易雲";
    LyricsCache: Lyrics, "Clear online cache", "lyrics cache|saved lyrics|歌词缓存|歌詞快取";
    Notifications: Desktop, "Now-playing notifications", "desktop notifications|桌面通知|通知";
    Minimize: Desktop, "Close button minimizes", "tray|close minimizes|托盘|系統匣|最小化";
    Backup: Desktop, "Backup archive", "backup|restore|备份|恢复|備份|還原|迁移|移轉";
    BackupSettings: Desktop, "App settings & shortcuts", "";
    BackupSources: Desktop, "Music sources & proxies", "";
    BackupEq: Desktop, "Equalizer presets", "eq presets";
    BackupLyrics: Desktop, "Lyrics selections & timing offsets", "";
    BackupCached: Desktop, "Include cached lyrics text", "包含缓存的歌词|包含快取的歌詞";
    BackupFavorites: Desktop, "Local & WebDAV favorites", "";
    BackupPlaylists: Desktop, "Cross-source local playlists", "";
    BackupSessions: Desktop, "Playback queues & sessions", "";
    BackupHistory: Desktop, "Local listening log", "listening history|播放历史|播放歷史";
    Theme: Appearance, "Theme", "dark|light|深色|浅色|淺色";
    Density: Appearance, "Row density", "song list density|歌曲列表密度|歌曲清單密度|行高|列高";
    Motion: Appearance, "Reduce motion", "animation|动画|動畫|动效|動效";
    Language: Appearance, "Language", "english|简体中文|繁體中文|locale";
    FileLogging: Logs, "Write logs to file", "logging|日志文件|日誌檔案";
    LogPath: Logs, "Open log directory", "打开日志|開啟日誌|复制日志|複製日誌";
    PlaybackSnapshot: Logs, "Playback snapshot", "";
    Memory: Logs, "Memory usage", "RAM|内存|記憶體";
}

impl Setting {
    // Buttons, group titles and choices already have localized labels. Point
    // them at their owning control rather than duplicating the translations.
    fn related_labels(self) -> &'static [&'static str] {
        match self {
            Self::Quality => &["Streaming & cache"],
            Self::CacheFolder => &[
                "Open folder",
                "Choose folder",
                "Clear audio cache",
                "Clear cover cache",
                "Scan",
            ],
            Self::Downloads => &["Clear offline files", "Go online", "Offline mode"],
            Self::OfflineSync => &["Unsaved offline changes", "Resend one"],
            Self::Output => &["Refresh devices", "System default"],
            Self::Overlay => &["Desktop overlay lyrics"],
            Self::Policy => &[
                "Online lyrics first",
                "Music source first",
                "Manual search only",
            ],
            Self::Lrclib | Self::Kugou | Self::Netease => &["Lyrics sources"],
            Self::Backup => &["Export backup…", "Restore backup…", "Backup & migration"],
            Self::Theme => &["Light", "Dark", "System"],
            Self::Density => &["Song list", "Compact", "Comfortable", "Standard"],
            Self::Motion => &["Motion"],
            Self::LogPath => &["Open log file", "Copy log report"],
            Self::Memory => &["Release image memory"],
            _ => &[],
        }
    }
}

fn normalize(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

struct Entry {
    target: Setting,
    names: Vec<String>,
    aliases: Vec<String>,
}

impl Entry {
    fn new(target: Setting) -> Self {
        let mut names = Vec::new();
        for locale in ["en", "zh-CN", "zh-TW"] {
            let name = target.label(locale);
            let category = match target {
                Setting::Shortcut(_, true) => t!("Global shortcuts", locale = locale).into(),
                Setting::Shortcut(_, false) => t!("App shortcuts", locale = locale).into(),
                _ => target.section().title_in(locale),
            };
            names.push(normalize(&name));
            for &label in target.related_labels() {
                names.push(normalize(&t!(label, locale = locale)));
            }
            if !matches!(target, Setting::Section(_)) {
                names.push(normalize(&format!("{category}{name}")));
            }
        }
        let aliases = target
            .aliases()
            .split('|')
            .filter(|s| !s.is_empty())
            .map(normalize)
            .collect();
        Self {
            target,
            names,
            aliases,
        }
    }

    fn rank(&self, query: &str) -> Option<u8> {
        if self.names.iter().any(|s| s == query) {
            return Some(0);
        }
        if self.aliases.iter().any(|s| s == query) {
            return Some(1);
        }
        self.names
            .iter()
            .chain(&self.aliases)
            .filter_map(|name| {
                if name.starts_with(query) {
                    Some(2)
                } else if name.contains(query) {
                    Some(3)
                } else {
                    None
                }
            })
            .min()
    }
}

fn matches(query: &str) -> Vec<Setting> {
    static INDEX: OnceLock<Vec<Entry>> = OnceLock::new();
    let query = normalize(query);
    if query.is_empty() {
        return Vec::new();
    }
    let index = INDEX.get_or_init(|| {
        SettingsSection::ALL
            .into_iter()
            .map(Setting::Section)
            .chain(Setting::ROWS.iter().copied())
            .chain(
                ShortcutAction::ALL
                    .into_iter()
                    .map(|action| Setting::Shortcut(action, false)),
            )
            .chain(
                ShortcutAction::GLOBAL_PLAYBACK
                    .into_iter()
                    .map(|action| Setting::Shortcut(action, true)),
            )
            .map(Entry::new)
            .collect()
    });
    let mut hits: Vec<_> = index
        .iter()
        .filter_map(|entry| Some((entry.rank(&query)?, entry.target)))
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().map(|(_, target)| target).collect()
}

#[derive(Default)]
pub(in crate::app) struct SettingsSearch {
    origin: Option<(SettingsSection, Pixels)>,
    pub(super) results: Vec<Setting>,
    pub(in crate::app) selected: Option<Setting>,
    pub(super) rail: ScrollHandle,
    pending: Rc<Cell<Option<Setting>>>,
}

impl SettingsSearch {
    pub(super) fn active(&self) -> bool {
        self.origin.is_some()
    }

    pub(super) fn update(
        &mut self,
        query: &str,
        section: SettingsSection,
        offset: Pixels,
    ) -> Option<(SettingsSection, Pixels)> {
        if query.trim().is_empty() {
            let origin = self.origin;
            self.reset();
            return origin;
        }
        self.origin.get_or_insert((section, offset));
        self.rail.set_offset(Default::default());
        self.results = matches(query);
        self.selected = self.results.first().copied();
        self.pending.set(self.selected);
        self.selected.map(|target| (target.section(), px(0.)))
    }

    pub(super) fn select(&mut self, target: Setting) -> bool {
        if !self.results.contains(&target) {
            return false;
        }
        self.selected = Some(target);
        self.pending.set(Some(target));
        true
    }

    pub(super) fn reset(&mut self) {
        self.origin = None;
        self.results.clear();
        self.selected = None;
        self.pending.set(None);
    }

    pub(super) fn mark(
        &self,
        target: Setting,
        row: gpui_kit::AnyElement,
        scroll: &ScrollHandle,
        cx: &App,
    ) -> gpui_kit::AnyElement {
        if self.selected != Some(target) {
            return row;
        }
        let p = palette(cx);
        div()
            .relative()
            .w_full()
            .min_w_0()
            .debug_selector(|| "settings-match".into())
            .rounded(px(tokens::radius::CONTROL))
            .bg(p.brand_soft)
            .child(row)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(tokens::radius::CONTROL))
                    .border_1()
                    .border_color(p.brand),
            )
            .when(self.pending.get() == Some(target), |this| {
                let pending = self.pending.clone();
                let scroll = scroll.clone();
                // Measure the real row after layout. A one-shot request avoids
                // pulling the user back on every poll or manual scroll.
                this.on_children_prepainted(move |bounds, window, cx| {
                    let Some(row) = bounds.first() else { return };
                    let viewport = scroll.bounds();
                    if viewport.size.height <= px(0.) {
                        return;
                    }
                    let inset = ((viewport.size.height - row.size.height) / 2.).max(px(0.));
                    let y = (scroll.offset().y + viewport.top() + inset - row.top())
                        .clamp(-scroll.max_offset().y, px(0.));
                    let pending = pending.clone();
                    let scroll = scroll.clone();
                    window.defer(cx, move |window, _| {
                        if pending.get() != Some(target) {
                            return;
                        }
                        pending.set(None);
                        scroll.set_offset(point(px(0.), y));
                        window.refresh();
                    });
                })
            })
            .into_any_element()
    }
}

/// Bind an actual rendered row rather than guessing its position among
/// optional controls, localized labels, dividers and variable-height cards.
pub(in crate::app) trait Searchable {
    fn searchable(self, target: Setting, app: &NavidromeApp, cx: &App) -> gpui_kit::AnyElement;
}

impl Searchable for gpui_kit::AnyElement {
    fn searchable(self, target: Setting, app: &NavidromeApp, cx: &App) -> gpui_kit::AnyElement {
        app.state
            .settings
            .search
            .mark(target, self, &app.settings_scroll, cx)
    }
}

#[cfg(test)]
mod tests;
