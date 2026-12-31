//! Decoded cover retention and image handles waiting for paired texture/asset release.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use gpui_kit::{App, Image, ImageSource, RenderImage, Window};

// Animated GIFs can consume many times the bytes of an equally sized PNG.
// Both limits are soft while the corresponding images are on screen.
const NATIVE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Default)]
struct NativeSlot {
    decoded: Weak<RenderImage>,
    bytes: u64,
}

impl NativeSlot {
    fn record(&mut self, image: &Arc<RenderImage>) {
        if self.decoded.as_ptr() == Arc::as_ptr(image) {
            return;
        }
        self.decoded = Arc::downgrade(image);
        self.bytes = (0..image.frame_count())
            .filter_map(|i| image.as_bytes(i))
            .map(|frame| frame.len() as u64)
            .sum();
    }
}

pub(in crate::app) struct CoverTextures {
    default_image_id: u64,
    capacity: usize,
    // Weak references to assets GPUI actually rendered. get_render_image()
    // starts a decode on cache miss, so neither stats nor eviction may use it.
    native: HashMap<u64, Rc<RefCell<NativeSlot>>>,
    used: VecDeque<Arc<Image>>,
    evicted: HashMap<u64, Arc<Image>>,
    retired: HashMap<u64, Arc<Image>>,
    /// 上一帧实际绘制过的封面。淘汰只允许命中"这一帧没再用到"的图片，
    /// 否则一屏可见封面多于容量时，每帧都会淘汰掉仍可见的封面，
    /// 下一帧又重解码 —— 表现为封面在正常图与默认图之间来回跳。
    active: std::collections::HashSet<u64>,
}

impl CoverTextures {
    pub(in crate::app) fn new(default_image_id: u64, capacity: usize) -> Self {
        assert!(capacity > 0);
        Self {
            default_image_id,
            capacity,
            native: HashMap::new(),
            used: VecDeque::new(),
            evicted: HashMap::new(),
            retired: HashMap::new(),
            active: std::collections::HashSet::new(),
        }
    }

    /// Only native GIFs and the animated detail header need full-size assets.
    /// Static thumbnails have their own display-sized RenderImage cache.
    pub(in crate::app) fn native_source(&mut self, image: Arc<Image>) -> ImageSource {
        let id = image.id();
        if id == self.default_image_id || self.retired.contains_key(&id) {
            return image.into();
        }
        self.mark_used(&image);
        let slot = self.native.entry(id).or_default().clone();
        ImageSource::from(move |window: &mut Window, cx: &mut App| {
            let rendered = image.clone().use_render_image(window, cx)?;
            slot.borrow_mut().record(&rendered);
            Some(Ok(rendered))
        })
    }

    fn decoded_bytes(&self, id: u64) -> Option<u64> {
        let slot = self.native.get(&id)?.borrow();
        (slot.decoded.strong_count() != 0).then_some(slot.bytes)
    }

    pub(in crate::app) fn stats(&self) -> (usize, usize, u64) {
        let mut count = 0;
        let mut bytes = 0;
        for size in self
            .used
            .iter()
            .filter_map(|image| self.decoded_bytes(image.id()))
        {
            count += 1;
            bytes += size;
        }
        (count, self.capacity, bytes)
    }

    /// Do not retain a compressed, never-rendered prefetch just to release it.
    pub(in crate::app) fn retire_native(&mut self, image: Arc<Image>) {
        if self.native.contains_key(&image.id()) {
            self.retire(image);
        }
    }

    pub(in crate::app) fn release(&mut self, window: &mut Window, cx: &mut App) {
        self.finish_frame();
        self.flush_releases(window, cx);
    }

    // A background trim isn't a new frame: keep the active set intact.
    pub(in crate::app) fn flush_releases(&mut self, window: &mut Window, cx: &mut App) {
        for image in self.drain_releases() {
            if let Some(slot) = self.native.remove(&image.id()) {
                if let Some(rendered) = slot.borrow().decoded.upgrade() {
                    if let Err(error) = window.drop_image(rendered) {
                        log::warn!("failed to release cover texture: {error}");
                    }
                }
                image.remove_asset(cx);
            }
        }
    }

    pub(in crate::app) fn evict_all_except(
        &mut self,
        protected_ids: &std::collections::HashSet<u64>,
    ) {
        let mut kept = VecDeque::with_capacity(self.used.len());
        while let Some(image) = self.used.pop_front() {
            let id = image.id();
            if protected_ids.contains(&id) {
                kept.push_back(image);
            } else {
                self.evicted.insert(id, image);
            }
        }
        self.used = kept;
    }

    fn mark_used(&mut self, image: &Arc<Image>) {
        let id = image.id();
        // Stale views cannot revive a retired source before its release is applied.
        if id == self.default_image_id || self.retired.contains_key(&id) {
            return;
        }
        // Reusing an evicted image before the UI flush cancels that eviction.
        self.evicted.remove(&id);
        self.active.insert(id);
        self.used.retain(|image| image.id() != id);
        self.used.push_front(image.clone());
    }

    /// Replaced source images must leave the retention budget immediately, while
    /// their handles stay alive until the window can release the decoded texture.
    fn retire(&mut self, image: Arc<Image>) {
        let id = image.id();
        if id == self.default_image_id {
            return;
        }
        self.used.retain(|image| image.id() != id);
        self.evicted.remove(&id);
        self.retired.insert(id, image);
    }

    #[cfg(test)]
    pub(in crate::app) fn reset(&mut self, source_images: impl IntoIterator<Item = Arc<Image>>) {
        let used = std::mem::take(&mut self.used);
        let evicted = std::mem::take(&mut self.evicted);
        for image in source_images
            .into_iter()
            .chain(used)
            .chain(evicted.into_values())
        {
            self.retire(image);
        }
    }

    #[cfg(test)]
    pub(super) fn take_releases(&mut self) -> Vec<Arc<Image>> {
        self.finish_frame();
        self.drain_releases()
    }

    fn finish_frame(&mut self) {
        // 只淘汰上一帧没参与绘制的封面；仍在屏幕上的封面无论有多少都保留。
        // 这样可见封面集合大于 `capacity` 时也不会产生抖动。
        let mut bytes = self.stats().2;
        let mut index = self.used.len();
        while index > 0 {
            index -= 1;
            if self.used.len() <= self.capacity && bytes <= NATIVE_BYTES {
                break;
            }
            let id = self.used[index].id();
            if self.active.contains(&id) {
                continue;
            }
            bytes -= self.decoded_bytes(id).unwrap_or_default();
            let image = self.used.remove(index).expect("valid retained image index");
            self.evicted.insert(id, image);
        }
        self.active.clear();
    }

    /// Keep handles alive until their window can release the atlas entries.
    fn drain_releases(&mut self) -> Vec<Arc<Image>> {
        let mut releases = std::mem::take(&mut self.retired);
        releases.extend(std::mem::take(&mut self.evicted));
        releases.into_values().collect()
    }
}

#[cfg(test)]
mod tests;
