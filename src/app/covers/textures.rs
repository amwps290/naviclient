//! Scheduling and applying paired releases from GPUI's window atlas and asset cache.

use crate::app::prelude::*;

// Static artwork is filtered directly to the size of its slot. Keep a small
// recent set only for native full-size images, never evicting the active scene.
pub(in crate::app) const MAX_DECODED_COVERS: usize = 12;

impl NavidromeApp {
    pub(in crate::app) fn native_cover(&self, image: Arc<GpuiImage>) -> gpui_kit::ImageSource {
        self.cover_textures.borrow_mut().native_source(image)
    }

    pub(in crate::app) fn queue_cover_asset_release(&self, image: Arc<GpuiImage>) {
        self.cover_thumbnails.borrow_mut().retire(image.id());
        self.cover_textures.borrow_mut().retire_native(image);
    }

    /// Called from the existing poll so even a hidden, non-rendering player
    /// can release old artwork. Current, preloaded and visible covers survive.
    pub(in crate::app) fn trim_idle_artwork(&mut self, window: &mut Window, cx: &mut App) {
        let Some(removed) = self.state.covers.trim_if_idle(std::time::Instant::now()) else {
            return;
        };
        let protected = self.state.covers.protected_image_ids();
        for image in removed {
            self.queue_cover_asset_release(image);
        }
        self.release_inactive_artwork(&protected, window, cx);
    }

    fn release_inactive_artwork(
        &self,
        protected: &HashSet<u64>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut textures = self.cover_textures.borrow_mut();
        textures.evict_all_except(protected);
        textures.flush_releases(window, cx);
        let mut thumbs = self.cover_thumbnails.borrow_mut();
        thumbs.clear_inactive(protected);
        for image in thumbs.drain_releases() {
            if let Err(error) = window.drop_image(image) {
                log::warn!("failed to release inactive cover thumbnail: {error}");
            }
        }
    }

    /// Release cached cover bytes, decoded GPU textures, and inactive thumbnails
    /// while preserving the currently playing track's cover.
    pub(in crate::app) fn purge_cover_memory_cache(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (usize, u64) {
        let mut protected_keys = HashSet::new();
        let mut protected_ids = HashSet::new();
        if let Some(song) = &self.state.now_playing {
            if let (Some(cover_id), Some(source)) = (
                song.cover_art.as_deref(),
                song.source.as_ref().or_else(|| self.session.source()),
            ) {
                protected_keys.insert(crate::source::MediaKey::new(source.clone(), cover_id));
                if let Some(img) = self.state.covers.image(source, cover_id) {
                    protected_ids.insert(img.id());
                }
            }
        }
        let (_, _, before_native_bytes) = self.cover_textures.borrow().stats();
        let (_, before_cover_bytes) = self.state.covers.stats();
        let (_, before_thumb_bytes) = self.cover_thumbnails.borrow().stats();

        let removed = self.state.covers.clear_except(&protected_keys);
        let removed_count = removed.len();
        for image in removed {
            self.queue_cover_asset_release(image);
        }
        self.release_inactive_artwork(&protected_ids, window, cx);

        let (_, after_cover_bytes) = self.state.covers.stats();
        let (_, after_thumb_bytes) = self.cover_thumbnails.borrow().stats();
        let freed = before_cover_bytes
            .saturating_sub(after_cover_bytes)
            .saturating_add(before_thumb_bytes.saturating_sub(after_thumb_bytes))
            as u64;
        let (_, _, after_native_bytes) = self.cover_textures.borrow().stats();
        (
            removed_count,
            freed + before_native_bytes.saturating_sub(after_native_bytes),
        )
    }
}
