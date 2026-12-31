//! Source identity is separate from queue origin (radio, daily mix, etc.).

use crate::app::playback::availability::SourceIssue;
use crate::app::prelude::*;
use crate::source::{ProviderKind, SourceId, SourceProfile};

#[derive(Clone)]
pub(super) struct SourceBadge {
    pub(super) title: SharedString,
    pub(super) description: SharedString,
    pub(super) reason: Option<SharedString>,
    icon: AppIcon,
}

impl SourceBadge {
    pub(super) fn for_row(
        config: &Config,
        owner: Option<&SourceId>,
        mixed: bool,
        issue: Option<SourceIssue>,
    ) -> Option<Self> {
        if !mixed && issue.is_none() {
            return None;
        }
        let (icon, provider, name) = match owner {
            Some(id) => source_name(config, id),
            None => (
                AppIcon::ServerOff,
                String::new(),
                t!("Unknown source").into_owned(),
            ),
        };
        let source = if provider.is_empty() || provider == name {
            name.clone()
        } else {
            format!("{provider} · {name}")
        };
        let reason = issue.map(SourceIssue::message);
        let description = match &reason {
            Some(reason) if reason.as_ref() != source => format!("{source} — {reason}"),
            _ => source,
        };
        Some(Self {
            title: name.into(),
            description: description.into(),
            reason,
            icon,
        })
    }

    pub(super) fn reason_view(&self) -> Option<(SharedString, SharedString)> {
        Some((self.reason.clone()?, self.description.clone()))
    }

    pub(super) fn render(self, with_origin: bool, cx: &App) -> gpui_kit::AnyElement {
        let p = palette(cx);
        let color = if self.reason.is_some() {
            cx.theme().danger
        } else {
            p.text_secondary
        };
        h_flex()
            .id("row-source")
            .debug_selector(|| "row-source".into())
            .max_w(relative(if with_origin { 0.4 } else { 0.48 }))
            .min_w_0()
            .gap(px(3.))
            .px(px(4.))
            .h(px(17.))
            .rounded(px(tokens::radius::CONTROL))
            .bg(color.opacity(0.10))
            .text_color(color)
            .aria_label(self.description.clone())
            .tooltip(move |window, cx| Tooltip::new(self.description.clone()).build(window, cx))
            .child(Icon::new(self.icon).with_size(px(12.)).flex_none())
            .child(
                div()
                    .min_w_0()
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .truncate()
                    .child(self.title),
            )
            .into_any_element()
    }
}

fn source_name(config: &Config, id: &SourceId) -> (AppIcon, String, String) {
    let (icon, provider) = match id.provider {
        ProviderKind::OpenSubsonic => (AppIcon::Server, "Navidrome".to_owned()),
        ProviderKind::Bilibili => (AppIcon::Video, "Bilibili".to_owned()),
        ProviderKind::WebDav => (AppIcon::Cloud, "WebDAV".to_owned()),
        ProviderKind::LocalFolder
            if id.profile_id == crate::local_playlists::EXTERNAL_FILES_PROFILE_ID =>
        {
            let files = t!("Local files").into_owned();
            return (AppIcon::Folder, files.clone(), files);
        }
        ProviderKind::LocalFolder => (AppIcon::Folder, t!("Local music").into_owned()),
    };
    let label = config.source_label(id);
    let short = if id.provider == ProviderKind::Bilibili {
        label.strip_prefix("Bilibili · ").unwrap_or(&label)
    } else {
        &label
    };
    // Human labels are not unique. Use configuration order for collisions,
    // without exposing profile IDs, usernames or URLs as a disambiguator.
    let ordinal = match id.provider {
        ProviderKind::OpenSubsonic => duplicate_ordinal(
            &id.profile_id,
            config
                .servers
                .iter()
                .filter(|server| server.label() == label)
                .map(|server| server.id.as_str()),
        ),
        _ => duplicate_ordinal(
            &id.profile_id,
            config.sources.iter().filter_map(|profile| {
                let (key, name) = match (profile, id.provider) {
                    (SourceProfile::WebDav { id, name, .. }, ProviderKind::WebDav)
                    | (SourceProfile::LocalFolder { id, name, .. }, ProviderKind::LocalFolder)
                    | (SourceProfile::Bilibili { id, name, .. }, ProviderKind::Bilibili) => {
                        (id, name)
                    }
                    _ => return None,
                };
                let matches = if name.trim().is_empty() {
                    config.source_label(&profile.id()) == label
                } else {
                    name.trim() == short
                };
                matches.then_some(key.as_str())
            }),
        ),
    };
    let short = ordinal.map_or_else(|| short.to_owned(), |n| format!("{n} · {short}"));
    (icon, provider, short)
}

fn duplicate_ordinal<'a>(key: &str, names: impl Iterator<Item = &'a str>) -> Option<usize> {
    let mut position = None;
    let mut count = 0;
    for id in names {
        count += 1;
        if key == id {
            position = Some(count);
        }
    }
    position.filter(|_| count > 1)
}

impl NavidromeApp {
    pub(super) fn row_source_badge(
        &self,
        scope: SongScope,
        song: &Song,
        mixed: bool,
        offline: crate::offline::OfflineTrackStatus,
    ) -> Option<SourceBadge> {
        if !matches!(
            scope,
            SongScope::LocalPlaylist | SongScope::Queue | SongScope::History
        ) {
            return None;
        }
        let issue = if scope == SongScope::LocalPlaylist && song.source.is_none() {
            Some(SourceIssue::Unknown)
        } else {
            self.track_issue(song, offline)
        };
        SourceBadge::for_row(&self.config, song.source.as_ref(), mixed, issue)
    }
}

#[cfg(test)]
mod tests;
