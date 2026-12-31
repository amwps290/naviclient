//! Provider ownership shared by transport, artwork and player-side operations.

use crate::app::prelude::*;
use crate::source::SourceId;

pub(in crate::app) fn configured_source(config: &Config, id: &SourceId) -> Option<MusicSource> {
    match id.provider {
        crate::source::ProviderKind::OpenSubsonic => {
            let server = config
                .servers
                .iter()
                .find(|server| server.id == id.profile_id && server.is_configured())?;
            MusicSource::opensubsonic_with_route(
                &server.id,
                &server.url,
                &server.username,
                &server.resolved_password(),
                config.route_for(id).ok()?,
            )
            .ok()
        }
        crate::source::ProviderKind::Bilibili => None,
        crate::source::ProviderKind::LocalFolder => {
            if id.profile_id == crate::local_playlists::EXTERNAL_FILES_PROFILE_ID {
                return Some(MusicSource::local_folder(
                    id.profile_id.clone(),
                    "Local files".to_string(),
                    Vec::new(),
                ));
            }
            let crate::source::SourceProfile::LocalFolder {
                id: profile_id,
                name,
                roots,
            } = config.sources.iter().find(|profile| profile.id() == *id)?
            else {
                return None;
            };
            Some(MusicSource::local_folder(
                profile_id.clone(),
                name.clone(),
                roots.clone(),
            ))
        }
        crate::source::ProviderKind::WebDav => {
            let crate::source::SourceProfile::WebDav {
                id: profile_id,
                name,
                base_url,
                root_path,
                username,
                password,
                password_in_keyring,
            } = config.sources.iter().find(|profile| profile.id() == *id)?
            else {
                return None;
            };
            if base_url.trim().is_empty() {
                return None;
            }
            let route = config.route_for(id).ok()?;
            let resolved_pw = crate::source::webdav::resolve_webdav_password(
                profile_id,
                password,
                *password_in_keyring,
            );
            MusicSource::webdav(
                profile_id.clone(),
                name.clone(),
                base_url.clone(),
                root_path.clone(),
                username.clone(),
                resolved_pw,
                route,
            )
            .ok()
        }
    }
}

impl NavidromeApp {
    pub(in crate::app) fn available_source(&self, id: &SourceId) -> Option<MusicSource> {
        if id.provider == crate::source::ProviderKind::OpenSubsonic {
            return configured_source(&self.config, id);
        }
        if matches!(
            id.provider,
            crate::source::ProviderKind::LocalFolder | crate::source::ProviderKind::WebDav
        ) {
            if let Some(existing) = self.source_by_id(id) {
                return Some(existing.clone());
            }
            return configured_source(&self.config, id);
        }
        let crate::source::SourceProfile::Bilibili { account_id, .. } = self
            .config
            .sources
            .iter()
            .find(|profile| profile.id() == *id)?
        else {
            return None;
        };
        let crate::app::settings::bilibili_state::AccountStatus::Ready(session) =
            self.bilibili_accounts.get(id)?
        else {
            return None;
        };
        if *account_id != Some(session.account_id()) {
            return None;
        }
        let route = self.config.route_for(id).ok()?;
        if let Some(MusicSource::Bilibili(provider)) = self.source_by_id(id) {
            return provider
                .with_session(session.clone(), route)
                .ok()
                .map(MusicSource::Bilibili);
        }
        crate::source::bilibili::BilibiliProvider::new(id.clone(), session.clone(), route)
            .ok()
            .map(MusicSource::Bilibili)
    }

    pub(in crate::app) fn browsing_bilibili(&self) -> bool {
        self.config
            .active_source
            .as_ref()
            .is_some_and(|id| id.provider == crate::source::ProviderKind::Bilibili)
    }

    pub(in crate::app) fn browsing_local_folder(&self) -> bool {
        self.config
            .active_source
            .as_ref()
            .is_some_and(|id| id.provider == crate::source::ProviderKind::LocalFolder)
    }

    pub(in crate::app) fn browsing_webdav(&self) -> bool {
        self.config
            .active_source
            .as_ref()
            .is_some_and(|id| id.provider == crate::source::ProviderKind::WebDav)
    }

    pub(in crate::app) fn switch_bilibili_source(&mut self, id: &SourceId) {
        if self.config.active_source.as_ref() == Some(id) {
            self.state.settings.close();
            self.state.view = View::Playlists;
            return;
        }
        if self.available_source(id).is_none() {
            self.notify_error(t!(
                "Bilibili account is not ready. Check its connection settings."
            ));
            return;
        }
        self.prepare_server_change();
        let mut next = self.config.clone();
        next.active_source = Some(id.clone());
        if config::save(&next).is_err() {
            self.notify_error(t!("Could not save source selection"));
            return;
        }
        self.config = next;
        self.reconnect_active_server();
        self.state.settings.close();
    }
    pub(in crate::app) fn browsing_owns_song(&self, song: &Song) -> bool {
        self.api
            .as_ref()
            .is_some_and(|api| song.belongs_to(api.id()))
    }

    pub(in crate::app) fn source_by_id(&self, id: &SourceId) -> Option<&MusicSource> {
        self.playback_source
            .as_ref()
            .filter(|api| api.id() == id)
            .or_else(|| self.api.as_ref().filter(|api| api.id() == id))
    }

    pub(in crate::app) fn source_for_song(&self, song: &Song) -> Option<&MusicSource> {
        match song.source.as_ref() {
            Some(id) => self.source_by_id(id),
            None => self.api.as_ref(),
        }
    }

    /// Explicit owners are authoritative even on a cache miss. Another
    /// library may reuse the very same cover ID for unrelated artwork.
    pub(in crate::app) fn song_cover_sources<'a>(
        &'a self,
        song: &'a Song,
    ) -> impl Iterator<Item = &'a SourceId> + 'a {
        cover_sources(
            song.source.as_ref(),
            self.session.source(),
            self.api.as_ref().map(MusicSource::id),
            self.playback_source.as_ref().map(MusicSource::id),
        )
    }

    pub(in crate::app) fn song_cover_image(&self, song: &Song) -> Option<&Arc<GpuiImage>> {
        let cover_id = song.cover_art.as_deref()?;
        for source in self.song_cover_sources(song) {
            if let Some(image) = self.state.covers.image(source, cover_id) {
                self.mark_cover_visible(source, cover_id);
                return Some(image);
            }
        }
        // 缓存里没有：按加载时会用的同一个 source 登记需求，由轮询补拉。
        // 所有渲染入口都经过这里，因此被大列表挤出缓存的封面会自动回来，
        // 不必在每个视图里各记一遍。
        let source = self
            .source_for_song(song)
            .map(|api| api.id().clone())
            .or_else(|| song.source.clone());
        self.demand_cover(source.as_ref(), cover_id, false);
        None
    }

    pub(in crate::app) fn browsing_cover_image(&self, id: &str) -> Option<&Arc<GpuiImage>> {
        let source = self.api.as_ref()?.id();
        let image = self.state.covers.image(source, id);
        if image.is_some() {
            self.mark_cover_visible(source, id);
        } else {
            self.demand_cover(Some(source), id, false);
        }
        image
    }

    /// 记录"本帧画出来了"的封面，轮询据此保护它们不被淘汰。
    pub(in crate::app) fn mark_cover_visible(&self, source: &SourceId, id: &str) {
        self.cover_visible
            .borrow_mut()
            .get_or_insert_default()
            .insert(crate::source::MediaKey::new(source.clone(), id));
    }

    pub(in crate::app) fn browsing_cover_palette(&self, id: &str) -> Option<(Hsla, Hsla)> {
        let source = self.api.as_ref()?.id();
        let palette = self.state.covers.palette(source, id);
        if palette.is_none() {
            self.demand_cover(Some(source), id, true);
        }
        palette
    }

    /// The active row of a mixed queue, not the library being browsed, owns playback.
    pub(in crate::app) fn other_playback_label(&self) -> Option<String> {
        let song = self.state.now_playing.as_ref()?;
        let owner = song
            .source
            .as_ref()
            .or_else(|| self.playback_source.as_ref().map(MusicSource::id))?;
        self.config.other_source_label(owner)
    }

    pub(in crate::app) fn playback_source_key(&self) -> String {
        self.playback_source
            .as_ref()
            .map(|api| api.id().cache_namespace())
            .unwrap_or_default()
    }

    /// Retire pending work carrying old source credentials or network settings while leaving already playing audio intact.
    pub(in crate::app) fn cancel_source_playback_work(&mut self, source: &SourceId) {
        self.start_resolution.cancel_source(source);
        self.preload_resolution.cancel_source(source);
        if self
            .playback_source
            .as_ref()
            .is_some_and(|api| api.id() == source)
        {
            self.cancel_next_preload();
            self.reconnect.cancel();
        }
    }

    pub(in crate::app) fn retire_playback_source(&mut self, source: &SourceId) {
        self.start_resolution.cancel_source(source);
        self.preload_resolution.cancel_source(source);
        if self
            .playback_source
            .as_ref()
            .is_none_or(|api| api.id() != source)
        {
            return;
        }
        self.save_session();
        self.persist_loudness();
        self.stop_playback();
        self.state.edit_queue().clear();
        self.state.queue_undo.clear();
        self.state.listening = Default::default();
        self.state.loudness = Default::default();
        self.session.bind(None, None);
        self.playback_source = None;
        self.playback_server = None;
        self.config.playback_source = None;
        self.config.resume_mixed_queue = false;
    }
}

fn cover_sources<'a>(
    owner: Option<&'a SourceId>,
    session: Option<&'a SourceId>,
    browsing: Option<&'a SourceId>,
    playing: Option<&'a SourceId>,
) -> impl Iterator<Item = &'a SourceId> {
    let candidates = match owner {
        Some(id) => [Some(id), None, None],
        None => [session, browsing, playing],
    };
    candidates.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::ProviderKind;

    #[test]
    fn explicit_owner_never_falls_back_to_an_unrelated_library_for_reused_artwork_ids() {
        let a = SourceId::new(ProviderKind::OpenSubsonic, "a");
        let b = SourceId::new(ProviderKind::WebDav, "a");
        let c = SourceId::new(ProviderKind::OpenSubsonic, "b");
        assert_eq!(
            cover_sources(Some(&c), Some(&a), Some(&a), Some(&b)).collect::<Vec<_>>(),
            [&c]
        );
        assert_eq!(
            cover_sources(None, Some(&a), Some(&b), None).collect::<Vec<_>>(),
            [&a, &b]
        );
    }
}
