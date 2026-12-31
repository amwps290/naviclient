use super::state::CoverCache;
use super::textures::MAX_DECODED_COVERS;
use crate::app::prelude::*;
use crate::msg::DecodedCover;
use crate::source::{ProviderKind, SourceId};
use gpui_kit::TestAppContext;

struct EmptyWindow;
impl Render for EmptyWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn artwork(index: usize) -> Arc<GpuiImage> {
    // Distinct IDs, identical dimensions and file sizes. No server or disk cache.
    let png = include_bytes!("../../../assets/default-cover-512.png");
    let mut bytes = Vec::with_capacity(png.len() + 8);
    bytes.extend_from_slice(png);
    bytes.extend_from_slice(&(index as u64).to_le_bytes());
    Arc::new(GpuiImage::from_bytes(GpuiImageFormat::Png, bytes))
}

fn rss() -> u64 {
    crate::memory_stats::sample_process_memory().map_or(0, |sample| sample.rss_bytes)
}

#[gpui_kit::test]
#[ignore = "run in a fresh test process with --ignored --nocapture --test-threads=1"]
fn cover_residency_probe(cx: &mut TestAppContext) {
    let (_, visual) = cx.add_window_view(|_, _| EmptyWindow);
    let source = SourceId::new(ProviderKind::OpenSubsonic, "fixture");
    let mut cache = CoverCache::default();
    let mut requests = LibraryRequests::default();
    let mut textures = CoverTextures::new(0, MAX_DECODED_COVERS);
    let start = rss();
    for index in 0..512 {
        let id = index.to_string();
        let request = cache.begin(&source, &id, false, &mut requests).unwrap();
        let cover = DecodedCover {
            image: Some(artwork(index)),
            palette: None,
        };
        let update = cache.complete(&request, Ok(cover)).unwrap();
        for image in update.evicted {
            textures.retire_native(image);
        }
        if index % 8 == 7 {
            drop(textures.take_releases());
        }
    }
    drop(textures.take_releases());
    let browse = rss();
    // Sample twice, allowing any tasks started by the first sample to run.
    let _ = textures.stats();
    visual.run_until_parked();
    let decoded = textures.stats().2;
    let logs = rss();
    let (count, compressed) = cache.stats();
    drop(
        cache
            .trim_if_idle(std::time::Instant::now() + Duration::from_secs(31))
            .unwrap(),
    );
    let idle = rss();
    eprintln!(
        "cover_probe: start_rss={start} browse_rss={browse} logs_rss={logs} entries={count} compressed={compressed} decoded={decoded} idle_rss={idle} idle_compressed={}",
        cache.stats().1,
    );
    assert_eq!(decoded, 0);
}

#[gpui_kit::test]
fn inspecting_or_retiring_unpainted_art_never_starts_a_decode(cx: &mut TestAppContext) {
    let (_, visual) = cx.add_window_view(|_, _| EmptyWindow);
    let mut textures = CoverTextures::new(0, 1);
    let image = artwork(1);
    // Constructing the element is not enough to need a native decode: it
    // may have been a virtual-list measurement or a clipped subtree.
    drop(textures.native_source(image.clone()));
    for _ in 0..3 {
        assert_eq!(textures.stats(), (0, 1, 0));
    }
    visual.update(|window, cx| {
        assert!(!image.is_asset_cached(cx));
        textures.retire_native(image.clone());
        textures.release(window, cx);
        assert!(!image.is_asset_cached(cx));
    });
    assert_eq!(Arc::strong_count(&image), 1);
}

struct NativeProbe {
    textures: CoverTextures,
    cover: Option<Arc<GpuiImage>>,
}
impl Render for NativeProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let textures = &mut self.textures;
        textures.release(window, cx);
        div().children(
            self.cover
                .clone()
                .map(|cover| img(textures.native_source(cover)).size(px(80.))),
        )
    }
}

#[gpui_kit::test]
fn real_native_decodes_are_counted_released_and_reloadable(cx: &mut TestAppContext) {
    let (probe, visual) = cx.add_window_view(|_, _| NativeProbe {
        textures: CoverTextures::new(0, 1),
        cover: None,
    });
    let source = artwork(2);
    for _ in 0..2 {
        probe.update(visual, |this, cx| {
            this.cover = Some(source.clone());
            cx.notify();
        });
        for _ in 0..2 {
            visual.run_until_parked();
            visual.update(|window, cx| window.draw(cx).clear(cx));
        }
        visual.update(|_, cx| {
            assert!(source.is_asset_cached(cx));
            assert_eq!(probe.read(cx).textures.stats(), (1, 1, 512 * 512 * 4));
        });
        probe.update(visual, |this, cx| {
            this.cover = None;
            this.textures.retire_native(source.clone());
            cx.notify();
        });
        visual.run_until_parked();
        visual.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(!source.is_asset_cached(cx));
            assert_eq!(probe.read(cx).textures.stats(), (0, 1, 0));
        });
    }
}
