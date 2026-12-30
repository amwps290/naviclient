use super::*;

fn input(width: f32) -> ShellInput {
    ShellInput {
        viewport_width: width,
        window_padding: 0.0,
        sidebar_preference_collapsed: false,
    }
}

#[test]
fn regular_window_uses_full_sidebar_and_page_padding() {
    let layout = shell_layout(input(1280.0));
    assert!(!layout.compact);
    assert!(!layout.sidebar_collapsed);
    assert_eq!(layout.sidebar_width, 200.0);
    assert_eq!(layout.page_padding, 32.0);
    assert_eq!(layout.player.margin(), 12.0);
    assert_eq!(layout.content_width, 1280.0 - 200.0 - 64.0);
}

#[test]
fn compact_window_auto_collapses_the_sidebar() {
    let layout = shell_layout(input(1039.0));
    assert!(layout.compact);
    assert!(layout.auto_collapsed);
    assert_eq!(layout.sidebar_width, 56.0);
    assert_eq!(layout.page_padding, 20.0);
    assert_eq!(layout.player.margin(), 8.0);
    assert_eq!(layout.queue_drawer_width, 320.0);
    assert_eq!(layout.content_width, 1039.0 - 56.0 - 40.0);
}

#[test]
fn threshold_width_is_regular() {
    assert!(!shell_layout(input(1040.0)).compact);
}

#[test]
fn collapsed_preference_is_not_auto_collapse() {
    let layout = shell_layout(ShellInput {
        sidebar_preference_collapsed: true,
        ..input(1280.0)
    });
    assert!(layout.sidebar_collapsed);
    assert!(!layout.auto_collapsed);
    assert_eq!(layout.content_width, 1280.0 - 56.0 - 64.0);
}

#[test]
fn player_clearance_accounts_for_dock_height_and_margins() {
    let regular = shell_layout(input(1280.0));
    assert_eq!(regular.player_clearance(), 72.0 + 12.0 * 2.0);
    let compact = shell_layout(input(1039.0));
    assert_eq!(compact.player_clearance(), 64.0 + 8.0 * 2.0);
}

#[test]
fn window_shadow_padding_is_excluded() {
    let layout = shell_layout(ShellInput {
        window_padding: 24.0,
        ..input(1280.0)
    });
    assert_eq!(layout.content_width, 1280.0 - 24.0 - 200.0 - 64.0);
}

#[test]
fn absurdly_small_window_never_goes_negative() {
    assert_eq!(shell_layout(input(10.0)).content_width, 0.0);
}

#[test]
fn the_dock_uses_drawable_width_and_reserves_both_rows_below_760() {
    for (width, mode, clearance) in [
        (1200., PlayerBarLayout::Wide, 96.),
        (960., PlayerBarLayout::Medium, 80.),
        (760., PlayerBarLayout::Compact, 80.),
        (759., PlayerBarLayout::Stacked, 100.),
        (479., PlayerBarLayout::Narrow, 100.),
    ] {
        for padding in [0., 24.] {
            let layout = shell_layout(ShellInput {
                window_padding: padding,
                ..input(width + padding)
            });
            assert_eq!(layout.player, mode);
            assert_eq!(layout.player_clearance(), clearance);
        }
    }
}
