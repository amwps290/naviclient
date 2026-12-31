//! Shared geometry for virtual song rows, artwork and scroll positions.

use crate::app::prelude::*;

impl SongListDensity {
    pub(in crate::app) const fn row_height(self) -> f32 {
        match self {
            Self::Comfortable => 64.0,
            Self::Standard => 56.0,
            Self::Compact => 48.0,
        }
    }

    pub(in crate::app) const fn cover_size(self) -> f32 {
        self.row_height() - 16.0
    }

    pub(super) const fn cover_column(self) -> f32 {
        self.cover_size() + 2.0 // 1px frame on each side
    }

    // GPUI may cache uniform row measurements by element ID. Keep the
    // established ID for the default layout, and keep the handle across IDs.
    pub(super) fn list_id(self, scope: SongScope) -> SharedString {
        match self {
            Self::Standard => format!("song-list-{scope}"),
            _ => format!("song-list-{scope}-{self:?}"),
        }
        .into()
    }

    pub(super) fn capped_height(self, len: usize, viewport: Pixels) -> Pixels {
        // An explicit height keeps short lists in multi-section pages from
        // reserving an entire viewport during Taffy's content-size pass.
        let cap = if viewport > px(0.0) {
            (viewport - px(32.0)).max(px(300.0))
        } else {
            px(600.0)
        };
        px(len as f32 * self.row_height()).min(cap)
    }

    pub(super) fn cover_range(self, len: usize, offset: f32, viewport: f32) -> Range<usize> {
        let height = self.row_height();
        let first = ((offset / height) as usize).min(len);
        // Include partially visible rows and another viewport of lookahead.
        let visible = ((viewport + offset % height) / height).ceil() as usize;
        let count = visible.saturating_mul(2).max(40);
        first..first.saturating_add(count).min(len)
    }

    fn rescale_scroll(
        self,
        previous: Self,
        handle: &UniformListScrollHandle,
        cursor: Option<usize>,
    ) {
        let scroll = &handle.0.borrow().base_handle;
        let offset = scroll.offset();
        // Preserve the first visible row and its fractional offset, not the
        // old pixel coordinate. Leave any pending scroll-to-item intact.
        let top = f32::from(-offset.y).max(0.0);
        let viewport = f32::from(scroll.bounds().size.height);
        let old_height = previous.row_height();
        let height = self.row_height();
        let max = (scroll.children_count() as f32 * height - viewport).max(0.0);
        let mut next = top / old_height * height;
        // Taller rows can push a visible cursor below the fold. Reveal it
        // minimally, but never jump back to a selection the user scrolled past.
        if let Some(index) = cursor {
            let start = index as f32 * old_height;
            if start >= top && start + old_height <= top + viewport {
                next = next.max((index as f32 + 1.0) * height - viewport);
            }
        }
        scroll.set_offset(point(offset.x, -px(next.min(max))));
    }
}

impl NavidromeApp {
    /// Called after a successful preference change or backup restore. Hidden
    /// scopes keep their own scroll handles, but must not start artwork loads.
    pub(in crate::app) fn sync_song_list_density(&mut self, previous: SongListDensity) {
        let density = self.config.song_list_density;
        if density == previous {
            return;
        }
        let cursor = self.state.song_selection.cursor();
        for (scope, handle) in self.song_list_scrolls.borrow().iter() {
            let selected = cursor
                .filter(|(owner, _)| owner == scope)
                .map(|(_, index)| index);
            density.rescale_scroll(previous, handle, selected);
        }
        self.maybe_load_visible_song_covers();
    }
}

#[cfg(test)]
mod tests;
