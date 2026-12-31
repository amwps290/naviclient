//! Initial loads, same-page refreshes and pagination have different recovery paths.
use super::empty_state::empty_panel;
use crate::app::library::paged_collection::PagedCollection;
use crate::app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum PageState {
    Loading,
    Empty,
    Content,
    Failed,
    RefreshFailed,
    MoreFailed,
}

impl PageState {
    pub(in crate::app) fn new(empty: bool, loading: bool, failed: bool) -> Self {
        match (empty, loading, failed) {
            (true, true, _) => Self::Loading,
            (true, false, true) => Self::Failed,
            (true, false, false) => Self::Empty,
            (false, false, true) => Self::RefreshFailed,
            (false, _, _) => Self::Content,
        }
    }

    pub(in crate::app) fn paged<T>(pages: &PagedCollection<T>) -> Self {
        if pages.failed_append() {
            Self::MoreFailed
        } else {
            Self::new(pages.is_empty(), pages.loading(), pages.failed())
        }
    }
}

/// Keep the retry next to retained content. Never put raw provider errors,
/// which may include endpoints or paths, in a persistent library banner.
fn recovery_row(message: SharedString, action: Button, cx: &App) -> gpui_kit::AnyElement {
    let p = palette(cx);
    h_flex()
        .debug_selector(|| "page-notice".into())
        .w_full()
        .min_w_0()
        .flex_none()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(px(tokens::radius::CONTROL))
        .bg(p.sunken)
        .child(
            div()
                .debug_selector(|| "page-notice-text".into())
                .flex_1()
                .min_w_0()
                .text_size(px(tokens::META))
                .text_color(p.text_secondary)
                .child(message),
        )
        .child(action)
        .into_any_element()
}

impl NavidromeApp {
    pub(in crate::app) fn source_setup_panel(&self, cx: &Context<Self>) -> gpui_kit::AnyElement {
        empty_panel(
            AppIcon::Server,
            t!("No active music source"),
            Some(t!("Add a music source or check its settings to browse your library.").into()),
            cx,
        )
        .child(
            surface_button("page-source-settings")
                .label(t!("Music sources"))
                .compact_action()
                .on_click(cx.listener(|this, _, window, cx| this.open_source_settings(window, cx))),
        )
        .into_any_element()
    }

    pub(in crate::app) fn go_online_button(&self, id: &'static str, cx: &Context<Self>) -> Button {
        let owner = self.api.as_ref().map(|api| api.id().clone());
        let view = self.state.view;
        surface_button(id)
            .label(t!("Go online"))
            .compact_action()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.state.view == view
                    && this.offline_mode_active()
                    && this.api.as_ref().map(MusicSource::id) == owner.as_ref()
                {
                    this.set_offline_mode(false, cx);
                }
            }))
    }

    pub(in crate::app) fn offline_panel(
        &self,
        id: &'static str,
        empty: bool,
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let action = self.go_online_button(id, cx);
        offline_feedback(empty, self.state.albums.is_empty(), action, cx)
    }

    pub(in crate::app) fn page_failure(
        &self,
        state: PageState,
        id: &'static str,
        retry: fn(&mut Self),
        cx: &Context<Self>,
    ) -> gpui_kit::AnyElement {
        let owner = self.api.as_ref().map(|api| api.id().clone());
        let view = self.state.view;
        let offline = self.offline_mode_active();
        let action = surface_button(id)
            .icon(AppIcon::Refresh)
            .label(t!("Retry"))
            .compact_action()
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.state.view == view
                    && this.offline_mode_active() == offline
                    && this.api.as_ref().map(MusicSource::id) == owner.as_ref()
                {
                    retry(this);
                    cx.notify();
                }
            }));
        failure_panel(state, self.state.connection.failed(), action, cx)
    }

    /// Lazy so a failed initial load cannot also render an empty grid. A
    /// retained snapshot remains interactive under its own retry banner.
    pub(in crate::app) fn collection_body(
        &self,
        state: PageState,
        id: &'static str,
        retry: fn(&mut Self),
        cx: &Context<Self>,
        render: impl FnOnce() -> gpui_kit::AnyElement,
    ) -> gpui_kit::AnyElement {
        match state {
            PageState::Failed => self.page_failure(state, id, retry, cx),
            PageState::RefreshFailed | PageState::MoreFailed => v_flex()
                .w_full()
                .gap_3()
                .child(self.page_failure(state, id, retry, cx))
                .child(render())
                .into_any_element(),
            PageState::Empty if self.offline_mode_active() => self.offline_panel(id, true, cx),
            _ => render(),
        }
    }
}

fn offline_feedback(
    empty: bool,
    source_empty: bool,
    action: Button,
    cx: &App,
) -> gpui_kit::AnyElement {
    if empty {
        // The offline album snapshot includes even tracks with no album tag.
        let title = if source_empty {
            t!("No downloads for this source")
        } else {
            t!("Nothing downloaded here")
        };
        let detail =
            t!("Go online to browse the full library and download music for offline playback.");
        empty_panel(AppIcon::Download, title, Some(detail.into()), cx)
            .child(action)
            .into_any_element()
    } else {
        recovery_row(
            t!("Offline mode — showing downloaded music only.").into(),
            action,
            cx,
        )
    }
}

fn failure_panel(
    state: PageState,
    connection_failed: bool,
    action: Button,
    cx: &App,
) -> gpui_kit::AnyElement {
    match state {
        PageState::RefreshFailed => recovery_row(
            t!("Refresh failed. Showing previously loaded items.").into(),
            action,
            cx,
        ),
        PageState::MoreFailed => recovery_row(
            t!("Could not load more albums. Your current list is still available.").into(),
            action,
            cx,
        ),
        _ => empty_panel(
            AppIcon::ServerOff,
            if connection_failed {
                t!("Connection failed")
            } else {
                t!("Could not load this section")
            },
            Some(t!("Check the music source and your connection, then retry.").into()),
            cx,
        )
        .child(action)
        .into_any_element(),
    }
}

#[cfg(test)]
mod tests;
