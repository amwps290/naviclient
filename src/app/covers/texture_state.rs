//! Decoded cover retention and image handles waiting for paired texture/asset release.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use gpui_kit::Image;

pub(in crate::app) struct CoverTextures {
    default_image_id: u64,
    capacity: usize,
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
            used: VecDeque::new(),
            evicted: HashMap::new(),
            retired: HashMap::new(),
            active: std::collections::HashSet::new(),
        }
    }

    pub(in crate::app) fn stats(&self) -> (usize, usize) {
        (self.used.len(), self.capacity)
    }

    pub(in crate::app) fn used_images(&self) -> impl Iterator<Item = &Arc<Image>> {
        self.used.iter()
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

    pub(in crate::app) fn mark_used(&mut self, image: &Arc<Image>) {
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
    pub(in crate::app) fn retire(&mut self, image: Arc<Image>) {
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

    /// Each image appears once per flush. Owning the handles avoids looking up
    /// an evicted image in a source cache that may already have been replaced.
    pub(in crate::app) fn take_releases(&mut self) -> Vec<Arc<Image>> {
        // 只淘汰上一帧没参与绘制的封面；仍在屏幕上的封面无论有多少都保留。
        // 这样可见封面集合大于 `capacity` 时也不会产生抖动。
        let mut index = self.used.len();
        while index > 0 {
            index -= 1;
            if self.used.len() <= self.capacity {
                break;
            }
            let id = self.used[index].id();
            if self.active.contains(&id) {
                continue;
            }
            let image = self.used.remove(index).expect("valid retained image index");
            self.evicted.insert(id, image);
        }
        self.active.clear();
        let mut releases = std::mem::take(&mut self.retired);
        releases.extend(std::mem::take(&mut self.evicted));
        releases.into_values().collect()
    }
}

#[cfg(test)]
mod tests;
