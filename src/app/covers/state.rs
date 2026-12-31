//! Cover data, in-flight request ownership, and bounded failure bookkeeping.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Hsla, Image as GpuiImage};

use super::artwork::cover_request_needed;
use crate::app::library::requests::{LibraryRequest, LibraryRequests};
use crate::msg::DecodedCover;
use crate::source::{MediaKey, SourceId};

const MAX_FAILED_COVERS: usize = 256;
/// 首次重试等待。失败的封面不再被永久拉黑：网络抖动、限流、服务端 5xx
/// 都是暂时的，之前"一次失败即本轮会话内永不重试"会让网格里随机几张
/// 封面永远停在默认图，正是用户看到的"时好时坏"。
const FAILURE_RETRY_BASE: Duration = Duration::from_secs(5);
/// 退避上限。持续失败的封面每 5 分钟才重试一次，避免无意义的请求风暴。
const FAILURE_RETRY_MAX: Duration = Duration::from_secs(300);
pub(in crate::app) const MAX_COVER_ENTRIES: usize = 512;
pub(in crate::app) const MAX_COVER_BYTES: usize = 32 * 1024 * 1024;
const IDLE_COVER_ENTRIES: usize = 96;
const IDLE_COVER_BYTES: usize = 8 * 1024 * 1024;
const TRIM_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CoverRequest {
    request: LibraryRequest,
    key: MediaKey,
    want_palette: bool,
}

impl CoverRequest {
    pub(in crate::app) fn source(&self) -> &SourceId {
        &self.key.source
    }

    pub(in crate::app) fn id(&self) -> &str {
        &self.key.remote_id
    }
}

#[derive(Default)]
struct CoverEntry {
    image: Option<Arc<GpuiImage>>,
    palette: Option<(Hsla, Hsla)>,
    /// A recognized image can fail palette extraction. Do not automatically
    /// retry that extraction forever from the same cached bytes.
    palette_attempted: bool,
}

struct PendingCover {
    request: CoverRequest,
    want_palette: bool,
}

/// 一次封面加载失败的退避状态。
#[derive(Clone, Copy, Debug)]
struct CoverFailure {
    attempts: u32,
    /// 早于此刻不再重试；到点后自动重新允许请求。
    retry_at: Instant,
}

impl CoverFailure {
    /// 第 `attempts` 次失败后的等待时长：指数退避并封顶。
    fn backoff(attempts: u32) -> Duration {
        FAILURE_RETRY_BASE
            .saturating_mul(1u32 << attempts.min(6))
            .min(FAILURE_RETRY_MAX)
    }

    fn next(attempts: u32, now: Instant) -> Self {
        Self {
            attempts: attempts.saturating_add(1),
            retry_at: now + Self::backoff(attempts),
        }
    }
}

#[derive(Default)]
pub(in crate::app) struct CoverCache {
    entries: HashMap<MediaKey, CoverEntry>,
    order: VecDeque<MediaKey>,
    image_bytes: usize,
    // Only real cover activity rearms the one-shot trim, not playback ticks.
    last_activity: Option<Instant>,
    pending: HashMap<MediaKey, PendingCover>,
    failed: HashMap<MediaKey, CoverFailure>,
    failed_order: VecDeque<MediaKey>,
    /// 常驻界面（播放条、歌词/全屏页、迷你窗口）用到的封面：永不淘汰。
    pinned: HashSet<MediaKey>,
    /// 上一帧实际绘制出来的封面：正在屏幕上，本轮淘汰不能动它们。
    visible: HashSet<MediaKey>,
}

#[derive(Default)]
pub(in crate::app) struct CoverUpdate {
    pub(in crate::app) replaced: Option<Arc<GpuiImage>>,
    pub(in crate::app) evicted: Vec<Arc<GpuiImage>>,
    pub(in crate::app) follow_up_palette: bool,
}

impl CoverCache {
    pub(in crate::app) fn stats(&self) -> (usize, usize) {
        let images = self
            .entries
            .values()
            .filter(|entry| entry.image.is_some())
            .count();
        (images, self.image_bytes)
    }

    pub(in crate::app) fn touch(&mut self, source: &SourceId, id: &str) {
        let key = MediaKey::new(source.clone(), id);
        if self.entries.contains_key(&key) {
            self.last_activity = Some(Instant::now());
            self.order.retain(|existing| existing != &key);
            self.order.push_front(key);
        }
    }

    /// 常驻分区：这些封面（播放条、歌词页、迷你播放器）永远不参与淘汰。
    pub(in crate::app) fn set_pinned(&mut self, keys: HashSet<MediaKey>) {
        self.pinned = keys;
    }

    /// 可见分区：上一帧实际绘制的封面，本轮淘汰跳过。调用方每帧整体替换。
    pub(in crate::app) fn set_visible(&mut self, keys: HashSet<MediaKey>) {
        if self.visible == keys {
            return;
        }
        self.last_activity = Some(Instant::now());
        for key in &keys {
            if self.entries.contains_key(key) {
                self.order.retain(|existing| existing != key);
                self.order.push_front(key.clone());
            }
        }
        self.visible = keys;
    }

    pub(in crate::app) fn retain_sources(
        &mut self,
        sources: &HashSet<SourceId>,
    ) -> Vec<Arc<GpuiImage>> {
        let retained: HashSet<_> = self
            .entries
            .iter()
            .filter(|(key, _)| sources.contains(&key.source))
            .filter_map(|(_, entry)| entry.image.as_ref().map(|image| image.id()))
            .collect();
        let removed: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, _)| !sources.contains(&key.source))
            .filter_map(|(_, entry)| entry.image.clone())
            .filter(|image| !retained.contains(&image.id()))
            .collect();
        self.entries.retain(|key, _| sources.contains(&key.source));
        self.order.retain(|key| sources.contains(&key.source));
        self.recompute_bytes();
        self.pending.retain(|key, _| sources.contains(&key.source));
        self.failed.retain(|key, _| sources.contains(&key.source));
        self.failed_order
            .retain(|key| sources.contains(&key.source));
        self.pinned.retain(|key| sources.contains(&key.source));
        self.visible.retain(|key| sources.contains(&key.source));
        removed
    }

    /// Evict cached cover entries not in `protected`, returning detached images
    /// whose GPUI textures/assets should be released.
    pub(in crate::app) fn clear_except(
        &mut self,
        protected: &HashSet<MediaKey>,
    ) -> Vec<Arc<GpuiImage>> {
        let retained_ids: HashSet<_> = self
            .entries
            .iter()
            .filter(|(key, _)| protected.contains(*key))
            .filter_map(|(_, entry)| entry.image.as_ref().map(|image| image.id()))
            .collect();
        let removed: Vec<_> = self
            .entries
            .iter()
            .filter(|(key, _)| !protected.contains(*key))
            .filter_map(|(_, entry)| entry.image.clone())
            .filter(|image| !retained_ids.contains(&image.id()))
            .collect();
        self.entries.retain(|key, _| protected.contains(key));
        self.order.retain(|key| protected.contains(key));
        self.recompute_bytes();
        removed
    }

    fn recompute_bytes(&mut self) {
        self.image_bytes = self
            .entries
            .values()
            .filter_map(|entry| entry.image.as_ref())
            .map(|image| image.bytes.len())
            .sum();
    }

    pub(in crate::app) fn trim_if_idle(&mut self, now: Instant) -> Option<Vec<Arc<GpuiImage>>> {
        if now.saturating_duration_since(self.last_activity?) < TRIM_AFTER {
            return None;
        }
        self.last_activity = None;
        Some(self.evict_to(IDLE_COVER_ENTRIES, IDLE_COVER_BYTES, None))
    }

    pub(in crate::app) fn protected_image_ids(&self) -> HashSet<u64> {
        self.pinned
            .iter()
            .chain(&self.visible)
            .filter_map(|key| self.entries.get(key)?.image.as_ref().map(|img| img.id()))
            .collect()
    }

    fn evict_to(
        &mut self,
        max_entries: usize,
        max_bytes: usize,
        protected: Option<&MediaKey>,
    ) -> Vec<Arc<GpuiImage>> {
        let mut evicted = Vec::new();
        while self.entries.len() > max_entries || self.image_bytes > max_bytes {
            let Some(victim_pos) = self.order.iter().rposition(|key| {
                Some(key) != protected
                    && !self.pinned.contains(key)
                    && !self.visible.contains(key)
                    && self.entries.contains_key(key)
            }) else {
                break;
            };
            let victim = self.order.remove(victim_pos).expect("valid victim index");
            if let Some(entry) = self.entries.remove(&victim) {
                if let Some(image) = entry.image {
                    self.image_bytes = self.image_bytes.saturating_sub(image.bytes.len());
                    let id = image.id();
                    let still_shared = self
                        .entries
                        .values()
                        .any(|other| other.image.as_ref().is_some_and(|img| img.id() == id));
                    if !still_shared {
                        evicted.push(image);
                    }
                }
            }
        }
        evicted
    }

    pub(in crate::app) fn image(&self, source: &SourceId, id: &str) -> Option<&Arc<GpuiImage>> {
        self.entries
            .get(&MediaKey::new(source.clone(), id))?
            .image
            .as_ref()
    }

    pub(in crate::app) fn palette(&self, source: &SourceId, id: &str) -> Option<(Hsla, Hsla)> {
        self.entries
            .get(&MediaKey::new(source.clone(), id))?
            .palette
    }

    #[cfg(test)]
    pub(in crate::app) fn images(&self) -> impl Iterator<Item = &Arc<GpuiImage>> {
        self.entries
            .values()
            .filter_map(|entry| entry.image.as_ref())
    }

    /// 该封面当前是否有请求在途。
    pub(in crate::app) fn is_pending(&self, source: &SourceId, id: &str) -> bool {
        self.pending
            .contains_key(&MediaKey::new(source.clone(), id))
    }

    /// 忘记某个封面的失败记录，下一次 `ensure_*` 立刻重试。
    pub(in crate::app) fn forget_failure(&mut self, source: &SourceId, id: &str) -> bool {
        let key = MediaKey::new(source.clone(), id);
        let removed = self.failed.remove(&key).is_some();
        if removed {
            self.failed_order.retain(|existing| existing != &key);
        }
        removed
    }

    /// 清空全部失败记录。重连、刷新媒体库、恢复网络后调用，
    /// 让此前失败的封面获得一次立即重试的机会。
    pub(in crate::app) fn clear_failures(&mut self) -> usize {
        let cleared = self.failed.len();
        self.failed.clear();
        self.failed_order.clear();
        cleared
    }

    pub(in crate::app) fn request_needed(
        &self,
        source: &SourceId,
        id: &str,
        want_palette: bool,
    ) -> bool {
        let key = MediaKey::new(source.clone(), id);
        if self
            .failed
            .get(&key)
            .is_some_and(|failure| failure.retry_at > Instant::now())
        {
            return false;
        }
        let entry = self.entries.get(&key);
        cover_request_needed(
            entry.is_some_and(|entry| entry.image.is_some()),
            entry.is_some_and(|entry| entry.palette.is_some()),
            want_palette && !entry.is_some_and(|entry| entry.palette_attempted),
        )
    }

    /// 是否欠着一次请求（忽略失败退避窗口），用于轮询把退避中的封面留在
    /// 待补队列里、到点后自动补拉，而不用等界面再发生一次重绘。
    pub(in crate::app) fn awaiting_retry(
        &self,
        source: &SourceId,
        id: &str,
        want_palette: bool,
    ) -> bool {
        let key = MediaKey::new(source.clone(), id);
        if self.pending.contains_key(&key) {
            return false;
        }
        let Some(failure) = self.failed.get(&key) else {
            return false;
        };
        // 退避窗口内才叫"等待重试"；窗口已过就该由 request_needed 放行。
        if failure.retry_at <= Instant::now() {
            return false;
        }
        let entry = self.entries.get(&key);
        cover_request_needed(
            entry.is_some_and(|entry| entry.image.is_some()),
            entry.is_some_and(|entry| entry.palette.is_some()),
            want_palette && !entry.is_some_and(|entry| entry.palette_attempted),
        )
    }

    pub(in crate::app) fn begin(
        &mut self,
        source: &SourceId,
        id: &str,
        want_palette: bool,
        requests: &mut LibraryRequests,
    ) -> Option<CoverRequest> {
        if !self.request_needed(source, id, want_palette) {
            return None;
        }
        let key = MediaKey::new(source.clone(), id);
        if let Some(pending) = self.pending.get_mut(&key) {
            // A feature/playing view can request color while a grid image is
            // still loading. Preserve that demand for the completion handler.
            pending.want_palette |= want_palette;
            return None;
        }
        let request = CoverRequest {
            request: requests.next(),
            key: key.clone(),
            want_palette,
        };
        self.pending.insert(
            key,
            PendingCover {
                request: request.clone(),
                want_palette,
            },
        );
        Some(request)
    }

    pub(in crate::app) fn complete(
        &mut self,
        request: &CoverRequest,
        result: Result<DecodedCover, String>,
    ) -> Option<CoverUpdate> {
        if self
            .pending
            .get(&request.key)
            .map(|pending| &pending.request)
            != Some(request)
        {
            return None;
        }
        let pending = self
            .pending
            .remove(&request.key)
            .expect("matching cover request exists");
        let decoded = match result {
            Ok(decoded) if decoded.image.is_some() || decoded.palette.is_some() => decoded,
            _ => {
                self.remember_failed(request.key.clone());
                return Some(CoverUpdate::default());
            }
        };
        // 成功即清除退避记录，避免旧失败影响后续 palette 补提。
        if self.failed.remove(&request.key).is_some() {
            self.failed_order
                .retain(|existing| existing != &request.key);
        }
        let entry = self.entries.entry(request.key.clone()).or_default();
        entry.palette_attempted |= request.want_palette || decoded.palette.is_some();
        if let Some(palette) = decoded.palette {
            entry.palette = Some(palette);
        }
        let mut previous_bytes = 0usize;
        let mut new_bytes = 0usize;
        let replaced = decoded.image.and_then(|image| {
            let image_id = image.id();
            new_bytes = image.bytes.len();
            let old = entry.image.replace(image);
            if let Some(prev) = &old {
                previous_bytes = prev.bytes.len();
            }
            old.filter(|previous| previous.id() != image_id)
        });
        if new_bytes > 0 || previous_bytes > 0 {
            self.image_bytes = self
                .image_bytes
                .saturating_sub(previous_bytes)
                .saturating_add(new_bytes);
        }
        let follow_up_palette = pending.want_palette
            && entry.image.is_some()
            && entry.palette.is_none()
            && !entry.palette_attempted;
        self.order.retain(|existing| existing != &request.key);
        self.order.push_front(request.key.clone());
        self.last_activity = Some(Instant::now());
        let evicted = self.evict_to(MAX_COVER_ENTRIES, MAX_COVER_BYTES, Some(&request.key));
        Some(CoverUpdate {
            replaced,
            evicted,
            follow_up_palette,
        })
    }

    fn remember_failed(&mut self, id: MediaKey) {
        let attempts = self.failed.get(&id).map_or(0, |failure| failure.attempts);
        let failure = CoverFailure::next(attempts, Instant::now());
        if self.failed.insert(id.clone(), failure).is_none() {
            self.failed_order.push_back(id);
        }
        while self.failed.len() > MAX_FAILED_COVERS {
            if let Some(oldest) = self.failed_order.pop_front() {
                self.failed.remove(&oldest);
            }
        }
    }
}

#[cfg(test)]
mod tests;
