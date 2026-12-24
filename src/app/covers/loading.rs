//! 封面加载：按需请求封面图、提取调色板、批量预取。

use super::artwork::{decode_cover, normalize_cover_bytes};
use crate::app::prelude::*;

/// 384 px 足够覆盖当前最大 180 logical-px 的网格封面（含 2x DPI 余量），
/// 比旧 500 px 解码纹理少约 41% 像素。
const COVER_REQUEST_SIZE: u32 = 384;
/// 单次数据响应最多预取的封面数。列表/网格还会有可见范围补齐
/// （`load_visible_song_covers` 与网格滚动回调），所以这里不是硬上限。
const MAX_COVER_PREFETCH_BATCH: usize = 120;

impl NavidromeApp {
    pub(in crate::app) fn ensure_cover(&mut self, cover_id: Option<&str>, want_palette: bool) {
        let source = self.api.clone();
        // 显式前台调用（打开详情页/开始播放）才越过失败退避；预取走 false。
        self.ensure_source_cover(source, cover_id, want_palette, want_palette);
    }

    pub(in crate::app) fn ensure_song_cover(&mut self, song: &Song, want_palette: bool) {
        let source = self.source_for_song(song).cloned().or_else(|| {
            song.source
                .as_ref()
                .and_then(|id| self.available_source(id))
        });
        self.ensure_source_cover(
            source,
            song.cover_art.as_deref(),
            want_palette,
            want_palette,
        );
    }

    fn ensure_source_cover(
        &mut self,
        api: Option<MusicSource>,
        cover_id: Option<&str>,
        want_palette: bool,
        retry_now: bool,
    ) {
        let Some(id) = cover_id else { return };
        let Some(api) = api else { return };
        // want_palette 为 true 只出现在用户显式打开详情页/开始播放的路径上，
        // 与网格预取（false）区分开。这代表一次明确的前台需求，
        // 因此直接越过失败退避重试，而不是让用户对着默认封面干等 5 分钟。
        if retry_now {
            self.state.covers.forget_failure(api.id(), id);
        }
        if let Some(image) = self.state.covers.image(api.id(), id).cloned() {
            self.state.covers.touch(api.id(), id);
            self.mark_cover_image_used(&image);
        }
        if !self.state.covers.request_needed(api.id(), id, want_palette) {
            return;
        }
        let url = match api.cover_url(id, COVER_REQUEST_SIZE) {
            Ok(url) => url,
            Err(error) => {
                self.notify_error(t!(
                    "Cover request failed: %{error}",
                    error = format!("{error:#}")
                ));
                return;
            }
        };
        let Some(request) =
            self.state
                .covers
                .begin(api.id(), id, want_palette, &mut self.library_requests)
        else {
            return;
        };
        let id = id.to_string();
        let config = self.config.clone();
        let source = api.id().clone();
        let tx = self.tx.clone();
        let cover_slots = self.cover_slots.clone();
        self.spawn_future(async move {
            // 整条加载管线限流，而不只是解码：大收藏库若同时下载几百张封面，
            // 每个任务都会在等待解码许可时持有完整字节，造成明显瞬时内存峰值。
            let _permit = cover_slots.acquire_owned().await;
            let offline_only =
                config.offline_mode && source.provider != crate::source::ProviderKind::LocalFolder;
            // 先查磁盘缓存，命中跳过网络；若旧磁盘缓存是超大原图，顺带降采样并回写。
            let result = match config::read_source_cover_cache(&config, &source, &id) {
                Some(bytes) => {
                    let original_len = bytes.len();
                    let normalized = normalize_cover_bytes(bytes);
                    if normalized.len() < original_len {
                        config::write_source_cover_cache(&config, &source, &id, &normalized);
                    }
                    Ok(normalized)
                }
                None if offline_only => Err("offline".to_string()),
                None => match api.get_bytes(&url).await {
                    Ok(bytes) => {
                        let normalized = normalize_cover_bytes(bytes);
                        config::write_source_cover_cache(&config, &source, &id, &normalized);
                        Ok(normalized)
                    }
                    Err(error) => Err(error_message(error)),
                },
            };
            let result = match result {
                Ok(bytes) => Ok(decode_cover(bytes, want_palette)),
                Err(error) => Err(error),
            };
            let _ = tx.send(Msg::Cover { request, result });
        });
    }

    pub(in crate::app) fn finish_cover(
        &mut self,
        request: CoverRequest,
        result: Result<crate::msg::DecodedCover, String>,
    ) {
        let Some(update) = self.state.covers.complete(&request, result) else {
            return;
        };
        // Free the replaced and LRU-evicted image slots before touching the successor.
        if let Some(previous) = update.replaced {
            self.queue_cover_asset_release(previous);
        }
        for evicted in update.evicted {
            self.queue_cover_asset_release(evicted);
        }
        if let Some(image) = self.state.covers.image(request.source(), request.id()) {
            self.mark_cover_image_used(image);
        }
        if update.follow_up_palette {
            let api = self.source_by_id(request.source()).cloned();
            self.ensure_source_cover(api, Some(request.id()), true, false);
        }
    }

    pub(in crate::app) fn prune_source_covers(&mut self) {
        let sources = self
            .api
            .iter()
            .chain(self.playback_source.iter())
            .map(|api| api.id().clone())
            .collect();
        for image in self.state.covers.retain_sources(&sources) {
            self.queue_cover_asset_release(image);
        }
    }

    /// 记录"当前画面需要但缓存里没有"的封面，稍后由轮询统一补拉。
    ///
    /// 渲染路径只有 `&self`，无法直接发起请求；如果不在渲染时登记需求，
    /// 被更大的列表挤出缓存的封面（例如先浏览一个大歌单再返回歌单列表）
    /// 就再也没有任何代码会重新请求它们，界面永久停在默认图。
    pub(in crate::app) fn demand_cover(
        &self,
        source: Option<&crate::source::SourceId>,
        id: &str,
        want_palette: bool,
    ) {
        let Some(source) = source else { return };
        // request_needed 同时覆盖了"已有图像""失败退避中""调色板已尝试过"三种
        // 不该再请求的情况；is_pending 避免请求在途时反复登记。
        if self.state.covers.is_pending(source, id) {
            return;
        }
        if !self.state.covers.request_needed(source, id, want_palette)
            && !self.state.covers.awaiting_retry(source, id, want_palette)
        {
            return;
        }
        let mut demand = self.cover_demand.borrow_mut();
        let entry = demand
            .entry(crate::source::MediaKey::new(source.clone(), id))
            .or_insert(false);
        *entry |= want_palette;
    }

    /// 发布封面分区：常驻区（播放条/歌词页/迷你播放器）永不淘汰，
    /// 可见区（上一帧画出来的）本轮淘汰跳过。
    ///
    /// 之前只有 LRU + 一个整体上限，浏览大歌单会把播放条和歌词页的封面
    /// 一起挤掉；而这两处是用户一直在看的，重新加载又必然慢一步。
    pub(in crate::app) fn sync_cover_partitions(&mut self) {
        let pinned: HashSet<crate::source::MediaKey> = self
            .state
            .now_playing
            .as_ref()
            .and_then(|song| {
                let cover_id = song.cover_art.as_deref()?;
                Some(
                    self.song_cover_sources(song)
                        .map(|source| crate::source::MediaKey::new(source.clone(), cover_id))
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default()
            .into_iter()
            .collect();
        self.state.covers.set_pinned(pinned);

        let visible: HashSet<_> = self.cover_visible.borrow_mut().drain().collect();
        if !visible.is_empty() {
            self.state.covers.set_visible(visible);
        }
    }

    /// 冲刷渲染期登记的封面需求。
    pub(in crate::app) fn flush_cover_demand(&mut self) {
        let demand: Vec<_> = {
            let mut pending = self.cover_demand.borrow_mut();
            if pending.is_empty() {
                return;
            }
            pending.drain().collect()
        };
        for (key, want_palette) in demand {
            let source = self
                .source_by_id(&key.source)
                .cloned()
                .or_else(|| self.available_source(&key.source));
            self.ensure_source_cover(source, Some(&key.remote_id), want_palette, false);
            // 仍处于失败退避中的封面留在待补队列，退避结束后由轮询自动补拉。
            if self
                .state
                .covers
                .awaiting_retry(&key.source, &key.remote_id, want_palette)
            {
                let mut pending = self.cover_demand.borrow_mut();
                let entry = pending.entry(key).or_insert(false);
                *entry |= want_palette;
            }
        }
    }

    pub(in crate::app) fn preload_covers(&mut self, ids: Vec<String>) {
        // 网格封面只用于显示，不需要提取调色板（调色板仅播放页/详情页配色用）。
        // 单次数据响应最多预取 80 张；歌曲列表滚动时还会按可见范围继续补齐。
        for id in ids.into_iter().take(MAX_COVER_PREFETCH_BATCH) {
            self.ensure_cover(Some(&id), false);
        }
    }
}

/// 网格滚动时按可见范围补齐封面请求。
///
/// 虚拟列表只实例化可见行，但封面数据是按 id 独立请求的：
/// 首批预取（`preload_covers`）之外的专辑如果不在这里补齐，
/// 滚动到时就会一直显示默认封面 —— 打开页面第一屏正常、
/// 往下翻逐渐变回默认图，正是用户看到的现象。
impl NavidromeApp {
    pub(in crate::app) fn load_visible_album_covers(
        &mut self,
        source: crate::app::library::album_grid::AlbumGridSource,
        offset: f32,
        viewport: f32,
        row_height: f32,
        columns: usize,
    ) {
        if row_height <= 0.0 || columns == 0 {
            return;
        }
        let columns = columns.max(1);
        let ids: Vec<String> = {
            let albums = source.items(&self.state);
            if albums.is_empty() {
                return;
            }
            let first_row = (offset / row_height).floor().max(0.0) as usize;
            let visible_rows = (viewport / row_height).ceil().max(1.0) as usize;
            // 上下各多取一屏，滚动时不会看到"先默认图再变正常图"。
            let start_row = first_row.saturating_sub(visible_rows);
            let end_row = (first_row + visible_rows * 2).min(albums.len().div_ceil(columns));
            albums[start_row * columns..(end_row * columns).min(albums.len())]
                .iter()
                .filter_map(|album| album.cover_art.clone())
                .collect()
        };
        self.preload_covers(ids);
    }

    pub(in crate::app) fn load_visible_artist_covers(
        &mut self,
        source: crate::app::library::artist_grid::ArtistGridSource,
        offset: f32,
        viewport: f32,
        row_height: f32,
        columns: usize,
    ) {
        if row_height <= 0.0 || columns == 0 {
            return;
        }
        let columns = columns.max(1);
        let ids: Vec<String> = {
            let artists = source.items(&self.state);
            if artists.is_empty() {
                return;
            }
            let first_row = (offset / row_height).floor().max(0.0) as usize;
            let visible_rows = (viewport / row_height).ceil().max(1.0) as usize;
            let start_row = first_row.saturating_sub(visible_rows);
            let end_row = (first_row + visible_rows * 2).min(artists.len().div_ceil(columns));
            artists[start_row * columns..(end_row * columns).min(artists.len())]
                .iter()
                .filter_map(|artist| artist.cover_art.clone())
                .collect()
        };
        self.preload_covers(ids);
    }
}
