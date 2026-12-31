use super::*;
use gpui_kit::component::Root;
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

struct DensityProbe(SongListDensity);

impl Render for DensityProbe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(420.)).child(density_settings(
            self.0,
            |this, density, cx| {
                this.0 = density;
                cx.notify();
            },
            cx,
        ))
    }
}

#[gpui_kit::test]
fn density_picker_exposes_all_three_modes_by_mouse_and_keyboard(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut probe = None;
    let window = cx.add_window(|window, cx| {
        let entity = cx.new(|_| DensityProbe(SongListDensity::default()));
        probe = Some(entity.clone());
        Root::new(entity, window, cx)
    });
    let probe = probe.unwrap();
    let mut visual = VisualTestContext::from_window(window.into(), cx);
    let draw = |visual: &mut VisualTestContext| {
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
    };
    draw(&mut visual);
    for (keys, expected) in [
        ("down enter", SongListDensity::Comfortable),
        ("down down down enter", SongListDensity::Compact),
        ("down down enter", SongListDensity::Standard),
    ] {
        let picker = visual.debug_bounds("song-list-density").unwrap();
        visual.simulate_click(picker.center(), Modifiers::default());
        draw(&mut visual);
        visual.simulate_keystrokes(keys);
        draw(&mut visual);
        assert_eq!(probe.read_with(&visual, |this, _| this.0), expected);
    }
}
