//! Shared favorite toggle button for songs, artists and albums.

use crate::app::prelude::*;
use gpui_kit::component::menu::PopupMenuItem;

impl NavidromeApp {
    pub(in crate::app) fn favorite_menu_item(
        &self,
        key: FavoriteKey,
        cx: &Context<Self>,
    ) -> PopupMenuItem {
        let owner = self.api.as_ref().map(|api| api.id().clone());
        let label = if self.state.favorites.is_starred(&key) {
            t!("Remove from favorites")
        } else {
            t!("Add to favorites")
        };
        PopupMenuItem::new(label)
            .disabled(self.state.favorites.is_pending(&key))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_favorite(owner.as_ref(), key.clone());
                cx.notify();
            }))
    }

    pub(in crate::app) fn favorite_button(
        &self,
        kind: FavoriteKind,
        id: &str,
        cx: &Context<Self>,
    ) -> Button {
        self.favorite_button_sized(kind, id, tokens::ICON_BUTTON_XS, cx)
    }

    pub(in crate::app) fn favorite_button_sized(
        &self,
        kind: FavoriteKind,
        id: &str,
        size: f32,
        cx: &Context<Self>,
    ) -> Button {
        let owner = self.api.as_ref().map(|api| api.id().clone());
        let key = FavoriteKey::new(kind, id);
        let starred = self.state.favorites.is_starred(&key);
        let pending = self.state.favorites.is_pending(&key);
        let kind_name = match kind {
            FavoriteKind::Artist => "artist",
            FavoriteKind::Album => "album",
            FavoriteKind::Song => "song",
        };

        let pop_revision = starred
            .then_some(self.recent_favorite_pop.as_ref())
            .flatten()
            .filter(|(recent_key, at, _)| {
                recent_key == &key && at.elapsed() < Duration::from_millis(360)
            })
            .map(|(_, _, rev)| *rev);
        let label = if starred {
            t!("Remove from favorites")
        } else {
            t!("Add to favorites")
        };
        let button_id = SharedString::from(format!("favorite-{kind_name}-{id}"));
        let button = if let Some(revision) = pop_revision {
            let base_icon = if size < 32.0 { 14.0_f32 } else { 16.0_f32 };
            let button = Button::new(button_id)
                .child(
                    Icon::new(AppIcon::HeartFilled)
                        .with_size(px(base_icon))
                        .with_animation(
                            SharedString::from(format!("favorite-pop-{kind_name}-{id}-{revision}")),
                            Animation::new(motion::EMPHASIZED),
                            move |icon, delta| {
                                let boost = motion::pop_curve(delta) * 3.5;
                                icon.with_size(px(base_icon + boost))
                            },
                        ),
                )
                .accessibility_label(label.clone())
                .tooltip(label)
                .ghost()
                .rounded(px(tokens::radius::FULL))
                .cursor_pointer()
                .p_0();
            let button = if size < 32.0 { button.small() } else { button };
            button.w(px(size)).h(px(size))
        } else {
            icon_button(
                button_id,
                if starred {
                    AppIcon::HeartFilled
                } else {
                    AppIcon::Heart
                },
                label,
                size,
            )
        };

        button
            .opacity(if pending { 0.6 } else { 1.0 })
            .text_color(if starred {
                palette(cx).brand
            } else {
                palette(cx).text_secondary
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_favorite(owner.as_ref(), key.clone());
                cx.notify();
            }))
    }
}
