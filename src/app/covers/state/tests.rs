use gpui_kit::{hsla, ImageFormat};

use super::*;

fn source() -> SourceId {
    SourceId::new(crate::source::ProviderKind::OpenSubsonic, "fixture")
}

fn image() -> Arc<GpuiImage> {
    Arc::new(GpuiImage::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../../assets/default-cover.png").to_vec(),
    ))
}

fn palette() -> (Hsla, Hsla) {
    (hsla(0.15, 0.5, 0.4, 1.0), hsla(0.3, 0.7, 0.6, 1.0))
}

fn decoded(image: Option<Arc<GpuiImage>>, palette: Option<(Hsla, Hsla)>) -> DecodedCover {
    DecodedCover { image, palette }
}

#[test]
fn requests_coalesce_per_id_and_cache_original_handles_and_palette() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let a = cache.begin(&source(), "a", true, &mut requests).unwrap();
    assert!(cache.begin(&source(), "a", false, &mut requests).is_none());
    let b = cache.begin(&source(), "b", false, &mut requests).unwrap();
    let cover = image();
    let update = cache
        .complete(&a, Ok(decoded(Some(cover.clone()), Some(palette()))))
        .unwrap();
    assert!(update.replaced.is_none());
    assert!(!update.follow_up_palette);
    assert!(Arc::ptr_eq(cache.image(&source(), "a").unwrap(), &cover));
    assert_eq!(cache.palette(&source(), "a"), Some(palette()));
    assert!(cache.begin(&source(), "a", true, &mut requests).is_none());
    assert!(cache
        .complete(&b, Ok(decoded(Some(cover.clone()), None)))
        .is_some());
    assert_eq!(cache.images().count(), 2);
    assert!(cache.images().all(|cached| Arc::ptr_eq(cached, &cover)));
}

#[test]
fn server_reset_rejects_old_success_and_failure_without_consuming_new_request() {
    let mut requests = LibraryRequests::default();
    let mut state = crate::app::AppState::default();
    let old = state
        .covers
        .begin(&source(), "same-id", true, &mut requests)
        .unwrap();
    state = crate::app::AppState::default();
    let current = state
        .covers
        .begin(&source(), "same-id", true, &mut requests)
        .unwrap();
    assert!(state
        .covers
        .complete(&old, Ok(decoded(Some(image()), Some(palette()))))
        .is_none());
    assert!(state
        .covers
        .complete(&old, Err("old failure".into()))
        .is_none());
    assert!(state.covers.image(&source(), "same-id").is_none());
    assert!(state.covers.palette(&source(), "same-id").is_none());
    assert!(state
        .covers
        .complete(&current, Ok(decoded(Some(image()), None)))
        .is_some());
    assert!(state.covers.image(&source(), "same-id").is_some());
}

#[test]
fn pending_grid_request_remembers_palette_demand_and_duplicates_cannot_consume_follow_up() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let grid = cache.begin(&source(), "a", false, &mut requests).unwrap();
    assert!(cache.begin(&source(), "a", true, &mut requests).is_none());
    assert!(cache.begin(&source(), "a", false, &mut requests).is_none());
    let cover = image();
    let update = cache
        .complete(&grid, Ok(decoded(Some(cover.clone()), None)))
        .unwrap();
    assert!(update.follow_up_palette);
    let follow_up = cache.begin(&source(), "a", true, &mut requests).unwrap();
    assert!(cache
        .complete(&grid, Ok(decoded(Some(image()), None)))
        .is_none());
    assert!(cache
        .complete(&grid, Err("duplicate error".into()))
        .is_none());
    let update = cache
        .complete(&follow_up, Ok(decoded(None, Some(palette()))))
        .unwrap();
    assert!(!update.follow_up_palette);
    assert!(update.replaced.is_none());
    assert!(Arc::ptr_eq(cache.image(&source(), "a").unwrap(), &cover));
    assert_eq!(cache.palette(&source(), "a"), Some(palette()));
    assert!(!cache.request_needed(&source(), "a", true));
}

#[test]
fn completed_grid_image_can_later_request_palette() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let grid = cache.begin(&source(), "a", false, &mut requests).unwrap();
    let update = cache
        .complete(&grid, Ok(decoded(Some(image()), None)))
        .unwrap();
    assert!(!update.follow_up_palette);
    assert!(!cache.request_needed(&source(), "a", false));
    assert!(cache.request_needed(&source(), "a", true));
    let follow_up = cache.begin(&source(), "a", true, &mut requests).unwrap();
    cache.complete(&follow_up, Ok(decoded(None, Some(palette()))));
    assert!(!cache.request_needed(&source(), "a", true));
}

#[test]
fn recognized_image_with_failed_palette_extraction_does_not_loop() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let request = cache.begin(&source(), "a", true, &mut requests).unwrap();
    // The PNG signature is recognized, but the image is too short to extract color.
    let result = crate::app::covers::artwork::decode_cover(b"\x89PNG\r\n\x1a\n".to_vec(), true);
    assert!(result.image.is_some());
    assert!(result.palette.is_none());
    let update = cache.complete(&request, Ok(result)).unwrap();
    assert!(!update.follow_up_palette);
    assert!(cache.image(&source(), "a").is_some());
    assert!(!cache.request_needed(&source(), "a", true));
    assert!(cache.begin(&source(), "a", true, &mut requests).is_none());
}

#[test]
fn failed_and_empty_decodes_do_not_create_entries_or_retry_repeatedly() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    for (id, result) in [
        ("failed", Err("offline".into())),
        ("empty", Ok(decoded(None, None))),
    ] {
        let request = cache.begin(&source(), id, false, &mut requests).unwrap();
        assert!(cache.begin(&source(), id, true, &mut requests).is_none());
        let update = cache.complete(&request, result).unwrap();
        assert!(!update.follow_up_palette);
        assert!(cache.image(&source(), id).is_none());
        assert!(cache.palette(&source(), id).is_none());
        assert!(!cache.request_needed(&source(), id, true));
        assert!(cache.begin(&source(), id, false, &mut requests).is_none());
        assert!(cache
            .complete(&request, Ok(decoded(Some(image()), Some(palette()))))
            .is_none());
    }
    assert!(cache.entries.is_empty());
    assert_eq!(cache.images().count(), 0);
}

#[test]
fn failure_cache_stays_bounded_and_evicted_ids_can_retry() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    for i in 0..=MAX_FAILED_COVERS {
        let request = cache
            .begin(&source(), &i.to_string(), false, &mut requests)
            .unwrap();
        cache.complete(&request, Err("failed".into()));
        // Duplicate failures must not alter FIFO ordering or consume capacity.
        assert!(cache.complete(&request, Err("duplicate".into())).is_none());
    }
    assert_eq!(cache.failed.len(), MAX_FAILED_COVERS);
    assert_eq!(cache.failed_order.len(), MAX_FAILED_COVERS);
    assert!(cache.entries.is_empty());
    assert!(cache.begin(&source(), "1", false, &mut requests).is_none());
    let retry = cache.begin(&source(), "0", false, &mut requests).unwrap();
    assert!(cache
        .complete(&retry, Ok(decoded(Some(image()), None)))
        .is_some());
    assert!(!cache.request_needed(&source(), "0", false));
}

#[test]
fn replacement_returns_old_handle_but_identical_image_ids_are_not_released() {
    let mut requests = LibraryRequests::default();
    for same_bytes in [true, false] {
        let mut cache = CoverCache::default();
        let grid = cache.begin(&source(), "a", false, &mut requests).unwrap();
        let original = image();
        cache.complete(&grid, Ok(decoded(Some(original.clone()), None)));
        let mut bytes = original.bytes.clone();
        if !same_bytes {
            // PNG permits trailing bytes; change the content hash while keeping a valid image.
            bytes.push(1);
        }
        let replacement = Arc::new(GpuiImage::from_bytes(ImageFormat::Png, bytes));
        let request = cache.begin(&source(), "a", true, &mut requests).unwrap();
        let update = cache
            .complete(
                &request,
                Ok(decoded(Some(replacement.clone()), Some(palette()))),
            )
            .unwrap();
        if same_bytes {
            assert!(update.replaced.is_none());
        } else {
            assert!(Arc::ptr_eq(update.replaced.as_ref().unwrap(), &original));
        }
        assert!(Arc::ptr_eq(
            cache.image(&source(), "a").unwrap(),
            &replacement
        ));
    }
}

#[test]
fn palette_without_image_still_requests_image_and_failed_follow_up_preserves_palette() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let request = cache.begin(&source(), "a", true, &mut requests).unwrap();
    cache.complete(&request, Ok(decoded(None, Some(palette()))));
    assert!(cache.image(&source(), "a").is_none());
    assert!(cache.request_needed(&source(), "a", false));
    let follow_up = cache.begin(&source(), "a", false, &mut requests).unwrap();
    cache.complete(&follow_up, Err("download failed".into()));
    assert_eq!(cache.palette(&source(), "a"), Some(palette()));
    assert!(!cache.request_needed(&source(), "a", false));
}

#[test]
fn same_cover_id_keeps_source_images_palettes_and_pending_results_separate() {
    let mut requests = LibraryRequests::default();
    let mut cache = CoverCache::default();
    let playing = SourceId::new(crate::source::ProviderKind::OpenSubsonic, "playing");
    let browsing = SourceId::new(crate::source::ProviderKind::Bilibili, "browsing");
    let old = cache.begin(&playing, "same", true, &mut requests).unwrap();
    let current = cache
        .begin(&browsing, "same", false, &mut requests)
        .unwrap();
    cache.complete(&old, Ok(decoded(Some(image()), Some(palette()))));
    assert!(cache.image(&browsing, "same").is_none());
    assert!(cache.palette(&browsing, "same").is_none());
    cache.complete(&current, Err("failed browser image".into()));
    assert!(cache.image(&playing, "same").is_some());
    assert_eq!(cache.palette(&playing, "same"), Some(palette()));
    assert!(cache
        .begin(&playing, "another", false, &mut requests)
        .is_some());
    assert!(cache
        .retain_sources(&HashSet::from([playing.clone()]))
        .is_empty());
    assert!(cache
        .complete(&current, Ok(decoded(Some(image()), None)))
        .is_none());
    assert!(!cache.request_needed(&playing, "same", true));
    assert!(cache.request_needed(&browsing, "same", false));
}

#[test]
fn retiring_another_source_cannot_release_a_shared_image_still_used_by_playback() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let playing = source();
    let other = SourceId::new(crate::source::ProviderKind::Bilibili, "other");
    for source in [&playing, &other] {
        let request = cache
            .begin(source, "same-image", false, &mut requests)
            .unwrap();
        cache.complete(&request, Ok(decoded(Some(image()), None)));
    }
    assert!(cache
        .retain_sources(&HashSet::from([playing.clone()]))
        .is_empty());
    assert!(cache.image(&playing, "same-image").is_some());
    assert!(cache.image(&other, "same-image").is_none());
}

#[test]
fn lru_eviction_respects_entry_and_byte_budgets_and_protects_touched_entries() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();

    let make_img = |tag: u8, size: usize| {
        let mut bytes = vec![tag; size];
        bytes[0] = tag;
        Arc::new(GpuiImage::from_bytes(ImageFormat::Png, bytes))
    };

    for (id, tag) in [("a", 1u8), ("b", 2), ("c", 3)] {
        let req = cache.begin(&src, id, false, &mut requests).unwrap();
        let img = make_img(tag, 100);
        cache.complete(&req, Ok(decoded(Some(img), None)));
    }
    assert_eq!(cache.stats(), (3, 300));

    // Touch "a" so "b" becomes least recently used.
    cache.touch(&src, "a");
    let protected = MediaKey::new(src.clone(), "c");
    let evicted = cache.evict_to(2, 1000, Some(&protected));
    assert_eq!(evicted.len(), 1);
    assert!(cache.image(&src, "b").is_none());
    assert!(cache.image(&src, "a").is_some());
    assert!(cache.image(&src, "c").is_some());
    assert_eq!(cache.stats(), (2, 200));

    // Byte budget eviction keeps only protected entry when budget is tighter.
    let evicted = cache.evict_to(10, 150, Some(&protected));
    assert_eq!(evicted.len(), 1);
    assert!(cache.image(&src, "a").is_none());
    assert!(cache.image(&src, "c").is_some());
    assert_eq!(cache.stats(), (1, 100));

    // clear_except retains protected entries and drops everything else.
    let keep = HashSet::from([protected]);
    assert!(cache.clear_except(&keep).is_empty());
    assert_eq!(cache.stats(), (1, 100));
    let removed = cache.clear_except(&HashSet::new());
    assert_eq!(removed.len(), 1);
    assert_eq!(cache.stats(), (0, 0));
}

#[test]
fn a_failed_cover_is_retried_after_its_backoff_window_instead_of_being_blacklisted() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    let request = cache.begin(&src, "flaky", false, &mut requests).unwrap();
    cache.complete(&request, Err("connection reset".into()));

    // 第一次失败后进入退避：暂时不再请求，避免请求风暴。
    assert!(!cache.request_needed(&src, "flaky", false));
    assert!(cache.begin(&src, "flaky", false, &mut requests).is_none());

    // 退避窗口过去后必须重新允许请求，否则该封面本轮会话永远停在默认图。
    let key = MediaKey::new(src.clone(), "flaky");
    cache
        .failed
        .get_mut(&key)
        .expect("failure recorded")
        .retry_at = Instant::now();
    assert!(cache.request_needed(&src, "flaky", false));
    let retry = cache.begin(&src, "flaky", false, &mut requests).unwrap();
    cache.complete(&retry, Ok(decoded(Some(image()), None)));
    assert!(cache.image(&src, "flaky").is_some());
    // 成功会同时清掉失败记录，后续 palette 补提不再被旧失败阻断。
    assert!(cache.palette(&src, "flaky").is_none());
    assert!(cache.begin(&src, "flaky", true, &mut requests).is_some());
}

#[test]
fn failure_backoff_grows_but_is_capped_and_cleared_on_success() {
    // 退避必须单调递增且有上限，否则持续失败的封面会变成请求风暴。
    let mut previous = Duration::ZERO;
    for attempts in 0..12 {
        let window = CoverFailure::backoff(attempts);
        assert!(window >= previous, "backoff must not shrink");
        assert!(window <= FAILURE_RETRY_MAX);
        previous = window;
    }
    assert_eq!(CoverFailure::backoff(0), FAILURE_RETRY_BASE);
    assert_eq!(CoverFailure::backoff(12), FAILURE_RETRY_MAX);

    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    for attempt in 0..8 {
        let request = cache
            .begin(&src, "flaky", false, &mut requests)
            .expect("retry allowed once the window elapsed");
        cache.complete(&request, Err("offline".into()));
        let failure = *cache
            .failed
            .get(&MediaKey::new(src.clone(), "flaky"))
            .expect("failure recorded");
        assert_eq!(failure.attempts, attempt + 1);
        cache
            .failed
            .get_mut(&MediaKey::new(src.clone(), "flaky"))
            .expect("failure recorded")
            .retry_at = Instant::now();
    }
    assert_eq!(cache.clear_failures(), 1);
    assert!(cache.request_needed(&src, "flaky", false));
    assert_eq!(cache.clear_failures(), 0);
}

#[test]
fn forgetting_one_failure_leaves_other_covers_backing_off() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    for id in ["a", "b"] {
        let request = cache.begin(&src, id, false, &mut requests).unwrap();
        cache.complete(&request, Err("offline".into()));
    }
    assert!(cache.forget_failure(&src, "a"));
    assert!(cache.request_needed(&src, "a", false));
    assert!(!cache.request_needed(&src, "b", false));
    assert!(!cache.forget_failure(&src, "a"));
}

#[test]
fn awaiting_retry_keeps_a_backed_off_cover_queued_until_its_window_elapses() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    let request = cache.begin(&src, "flaky", false, &mut requests).unwrap();
    // 退避期间既不立即请求，也仍然"欠着一次"：轮询据此保留需求。
    cache.complete(&request, Err("offline".into()));
    assert!(!cache.request_needed(&src, "flaky", false));
    assert!(cache.awaiting_retry(&src, "flaky", false));

    // 退避窗口过去后不再是"等待重试"，而是可以直接请求。
    cache
        .failed
        .get_mut(&MediaKey::new(src.clone(), "flaky"))
        .expect("failure recorded")
        .retry_at = Instant::now();
    assert!(cache.request_needed(&src, "flaky", false));
    assert!(!cache.awaiting_retry(&src, "flaky", false));

    // 成功之后不再欠任何请求。
    let retry = cache.begin(&src, "flaky", false, &mut requests).unwrap();
    cache.complete(&retry, Ok(decoded(Some(image()), None)));
    assert!(!cache.awaiting_retry(&src, "flaky", false));
}

#[test]
fn awaiting_retry_tracks_palette_demand_only_while_the_palette_is_still_missing() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    let request = cache.begin(&src, "art", true, &mut requests).unwrap();
    cache.complete(&request, Ok(decoded(Some(image()), None)));
    // 图像已在，调色板缺失 → 仍欠一次 palette 补提。
    let entry = cache
        .entries
        .get_mut(&MediaKey::new(src.clone(), "art"))
        .expect("image cached");
    entry.palette_attempted = false;
    cache.remember_failed(MediaKey::new(src.clone(), "art"));
    assert!(cache.awaiting_retry(&src, "art", true));
    assert!(!cache.awaiting_retry(&src, "art", false));
}

fn unique_image(tag: u8) -> Arc<GpuiImage> {
    let mut bytes = include_bytes!("../../../../assets/default-cover.png").to_vec();
    bytes[8] = tag;
    Arc::new(GpuiImage::from_bytes(ImageFormat::Png, bytes))
}

#[test]
fn pinned_and_visible_covers_are_never_evicted() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    for (index, id) in ["playing", "on-screen", "cold"].into_iter().enumerate() {
        let req = cache.begin(&src, id, false, &mut requests).unwrap();
        let image = unique_image(index as u8 + 1);
        cache.complete(&req, Ok(decoded(Some(image), None)));
    }
    cache.set_pinned(HashSet::from([MediaKey::new(src.clone(), "playing")]));
    cache.set_visible(HashSet::from([MediaKey::new(src.clone(), "on-screen")]));

    // 预算压到 1 条：仍只能淘汰既不在常驻区也不在可见区的那一张。
    let protected = MediaKey::new(src.clone(), "playing");
    let evicted = cache.evict_to(1, usize::MAX, Some(&protected));
    assert_eq!(evicted.len(), 1);
    assert!(cache.image(&src, "playing").is_some());
    assert!(cache.image(&src, "on-screen").is_some());
    assert!(cache.image(&src, "cold").is_none());
}

#[test]
fn visible_set_is_replaced_each_frame_and_stale_keys_stop_protecting() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    for (index, id) in ["a", "b"].into_iter().enumerate() {
        let req = cache.begin(&src, id, false, &mut requests).unwrap();
        let image = unique_image(index as u8 + 1);
        cache.complete(&req, Ok(decoded(Some(image), None)));
    }
    cache.set_visible(HashSet::from([MediaKey::new(src.clone(), "a")]));
    assert!(cache.image(&src, "a").is_some());
    // 下一帧只画了 b：a 不再受保护，可被淘汰。
    cache.set_visible(HashSet::from([MediaKey::new(src.clone(), "b")]));
    let protected = MediaKey::new(src.clone(), "b");
    let evicted = cache.evict_to(1, usize::MAX, Some(&protected));
    assert_eq!(evicted.len(), 1);
    assert!(cache.image(&src, "a").is_none());
    assert!(cache.image(&src, "b").is_some());
}

#[test]
fn visible_protection_survives_retaining_sources_of_another_server() {
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let src = source();
    let other = SourceId::new(crate::source::ProviderKind::Bilibili, "other");
    let req = cache.begin(&other, "x", false, &mut requests).unwrap();
    cache.complete(&req, Ok(decoded(Some(image()), None)));
    cache.set_visible(HashSet::from([MediaKey::new(other.clone(), "x")]));
    cache.retain_sources(&HashSet::from([src.clone()]));
    assert!(cache.visible.is_empty());
    assert!(cache.image(&other, "x").is_none());
}

#[test]
fn idle_trimming_is_one_shot_and_protects_visible_playing_and_preloaded_art() {
    let mut cache = CoverCache::default();
    let src = source();
    let mut requests = LibraryRequests::default();
    let key = |i: usize| MediaKey::new(src.clone(), i.to_string());
    for i in 0..IDLE_COVER_ENTRIES + 24 {
        let request = cache
            .begin(&src, &i.to_string(), false, &mut requests)
            .unwrap();
        let image = GpuiImage::from_bytes(ImageFormat::Png, vec![i as u8; 256]);
        cache.complete(&request, Ok(decoded(Some(Arc::new(image)), None)));
    }
    cache.set_pinned(HashSet::from([key(0), key(1)]));
    cache.set_visible(HashSet::from([key(2)]));
    let last = cache.last_activity.unwrap();
    assert!(cache
        .trim_if_idle(last + TRIM_AFTER - Duration::from_millis(1))
        .is_none());
    cache.set_visible(HashSet::from([key(2)]));
    let released = cache.trim_if_idle(last + TRIM_AFTER).unwrap();
    assert_eq!(released.len(), 24);
    assert_eq!(
        cache.stats(),
        (IDLE_COVER_ENTRIES, IDLE_COVER_ENTRIES * 256)
    );
    assert_eq!(cache.protected_image_ids().len(), 3);
    assert!(cache.trim_if_idle(last + TRIM_AFTER * 4).is_none());
    // Scrolling back to a cold key can request its disk-cached copy immediately.
    let reload = cache.begin(&src, "3", false, &mut requests).unwrap();
    cache.complete(&reload, Ok(decoded(Some(released[0].clone()), None)));
    assert!(cache.image(&src, "3").is_some());
    assert!(cache.trim_if_idle(Instant::now()).is_none());
    assert_eq!(
        cache
            .trim_if_idle(Instant::now() + TRIM_AFTER)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn visible_art_can_exceed_the_idle_byte_budget_until_the_view_changes() {
    let mut cache = CoverCache::default();
    let src = source();
    let mut requests = LibraryRequests::default();
    let bytes = IDLE_COVER_BYTES / 2 + 1;
    for (name, tag) in [("first", 1), ("second", 2)] {
        let req = cache.begin(&src, name, false, &mut requests).unwrap();
        let image = Arc::new(GpuiImage::from_bytes(ImageFormat::Png, vec![tag; bytes]));
        cache.complete(&req, Ok(decoded(Some(image), None)));
    }
    let first = MediaKey::new(src.clone(), "first");
    let second = MediaKey::new(src.clone(), "second");
    cache.set_visible(HashSet::from([first, second.clone()]));
    assert!(cache
        .trim_if_idle(Instant::now() + TRIM_AFTER)
        .unwrap()
        .is_empty());
    cache.set_visible(HashSet::from([second]));
    assert_eq!(
        cache
            .trim_if_idle(Instant::now() + TRIM_AFTER)
            .unwrap()
            .len(),
        1
    );
    assert!(cache.image(&src, "second").is_some());
    assert_eq!(cache.stats(), (1, bytes));
}
