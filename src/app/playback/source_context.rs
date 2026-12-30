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

    /// Look up a song's decoded cover.
    ///
    /// The cover is stored under whichever source `ensure_song_cover` resolved,
    /// which may be the browsing API or the playback source rather than
    /// `song.source`/`session.source`. Reading only those two meant a cover
    /// that had loaded successfully could still render as the placeholder, so
    /// every candidate source that `ensure_song_cover` could have used is
    /// consulted here in the same order.
    /// 同一首歌的封面可能落在下列任一 source 下（列表数据常只带
    /// `song.source`，而加载用的是解析出的音源）。图像、调色板与需求登记
    /// 必须使用同一组候选，否则加载成功仍会读不到。
    pub(in crate::app) fn song_cover_sources<'a>(
        &'a self,
        song: &'a Song,
    ) -> impl Iterator<Item = &'a SourceId> + 'a {
        song.source
            .as_ref()
            .or_else(|| self.session.source())
            .into_iter()
            .chain(self.api.as_ref().map(|api| api.id()))
            .chain(self.playback_source.as_ref().map(|api| api.id()))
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

    pub(in crate::app) fn playback_source_label(&self) -> String {
        let Some(api) = self.playback_source.as_ref() else {
            return String::new();
        };
        match api.id().provider {
            crate::source::ProviderKind::OpenSubsonic => self
                .config
                .servers
                .iter()
                .find(|server| server.id == api.id().profile_id)
                .map(ServerProfile::label)
                .unwrap_or_else(|| "OpenSubsonic".to_string()),
            crate::source::ProviderKind::Bilibili => "Bilibili".to_string(),
            crate::source::ProviderKind::LocalFolder => self
                .config
                .sources
                .iter()
                .find(|profile| profile.id() == *api.id())
                .and_then(|profile| match profile {
                    crate::source::SourceProfile::LocalFolder { name, .. }
                        if !name.trim().is_empty() =>
                    {
                        Some(name.trim().to_string())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| t!("Local music").to_string()),
            crate::source::ProviderKind::WebDav => self
                .config
                .sources
                .iter()
                .find(|profile| profile.id() == *api.id())
                .and_then(|profile| match profile {
                    crate::source::SourceProfile::WebDav { name, .. }
                        if !name.trim().is_empty() =>
                    {
                        Some(name.trim().to_string())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "WebDAV".to_string()),
        }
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
