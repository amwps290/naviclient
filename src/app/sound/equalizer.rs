//! Equalizer audio updates, slider synchronization, and deferred config saves.

use super::equalizer_state::{EqualizerSaveRequest, EQUALIZER_SAVE_DELAY};
use crate::app::prelude::*;

impl NavidromeApp {
    pub(in crate::app) fn set_eq_band(
        &mut self,
        band: usize,
        gain_db: f32,
        cx: &mut Context<Self>,
    ) {
        if self.equalizer.matches_animated_band(band, gain_db) {
            return;
        }
        self.equalizer.cancel_slider_animation();
        if let Some(request) = self
            .equalizer
            .set_band(&mut self.config.equalizer, band, gain_db)
        {
            self.apply_equalizer_change(request, cx);
        }
    }

    pub(in crate::app) fn set_eq_preamp(&mut self, preamp_db: f32, cx: &mut Context<Self>) {
        if self.equalizer.matches_animated_preamp(preamp_db) {
            return;
        }
        self.equalizer.cancel_slider_animation();
        if let Some(request) = self
            .equalizer
            .set_preamp(&mut self.config.equalizer, preamp_db)
        {
            self.apply_equalizer_change(request, cx);
        }
    }

    pub(in crate::app) fn set_eq_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(request) = self
            .equalizer
            .set_enabled(&mut self.config.equalizer, enabled)
        {
            self.apply_equalizer_change(request, cx);
        }
    }

    pub(in crate::app) fn set_eq_preset(
        &mut self,
        gains: [f32; 10],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_eq_preset_with_preamp(0.0, gains, window, cx);
    }

    pub(in crate::app) fn set_eq_preset_with_preamp(
        &mut self,
        preamp_db: f32,
        gains: [f32; 10],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start_preamp = match self.eq_preamp_slider.read(cx).value() {
            SliderValue::Single(v) => v,
            SliderValue::Range(_, v) => v,
        };
        let mut start_gains = [0.0_f32; 10];
        for (slot, slider) in start_gains.iter_mut().zip(&self.eq_sliders) {
            *slot = match slider.read(cx).value() {
                SliderValue::Single(v) => v,
                SliderValue::Range(_, v) => v,
            };
        }
        let request =
            self.equalizer
                .set_preset_with_preamp(&mut self.config.equalizer, preamp_db, gains);
        let target_preamp = self.config.equalizer.preamp_db;
        let target_gains = self.config.equalizer.gains_db;
        let unchanged = (start_preamp - target_preamp).abs() < 0.01
            && start_gains
                .iter()
                .zip(target_gains)
                .all(|(a, b)| (a - b).abs() < 0.01);
        if unchanged {
            self.equalizer.cancel_slider_animation();
            self.eq_preamp_slider
                .update(cx, |slider, cx| slider.set_value(target_preamp, window, cx));
            for (slider, gain) in self.eq_sliders.iter().zip(target_gains) {
                slider.update(cx, |slider, cx| slider.set_value(gain, window, cx));
            }
        } else {
            let generation = self
                .equalizer
                .begin_slider_animation(start_preamp, start_gains);
            cx.spawn_in(window, async move |this, cx| {
                let started = std::time::Instant::now();
                let duration = motion::STANDARD;
                loop {
                    Timer::after(Duration::from_millis(16)).await;
                    let raw = (started.elapsed().as_secs_f32() / duration.as_secs_f32())
                        .clamp(0.0, 1.0);
                    let eased = motion::ease_out_cubic(raw);
                    let frame_preamp = motion::lerp(start_preamp, target_preamp, eased);
                    let mut frame_gains = [0.0_f32; 10];
                    for i in 0..10 {
                        frame_gains[i] = motion::lerp(start_gains[i], target_gains[i], eased);
                    }
                    let keep_going = this
                        .update_in(cx, |this, window, cx| {
                            if !this.equalizer.is_slider_animation_active(generation) {
                                return false;
                            }
                            this.equalizer.set_animated_slider_frame(
                                generation,
                                frame_preamp,
                                frame_gains,
                            );
                            this.eq_preamp_slider.update(cx, |slider, cx| {
                                slider.set_value(frame_preamp, window, cx)
                            });
                            for (slider, gain) in this.eq_sliders.iter().zip(frame_gains) {
                                slider.update(cx, |slider, cx| slider.set_value(gain, window, cx));
                            }
                            if raw >= 1.0 {
                                this.equalizer.finish_slider_animation(generation);
                                false
                            } else {
                                true
                            }
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
            })
            .detach();
        }
        if let Some(request) = request {
            self.apply_equalizer_change(request, cx);
        }
    }

    pub(in crate::app) fn save_eq_custom_preset(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self.eq_preset_name_input.read(cx).value().to_string();
        if let Some(request) = self
            .equalizer
            .save_custom_preset(&mut self.config.equalizer, &name)
        {
            self.eq_preset_name_input
                .update(cx, |input, cx| input.set_value(String::new(), window, cx));
            self.apply_equalizer_change(request, cx);
        }
    }

    pub(in crate::app) fn delete_eq_custom_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(request) = self
            .equalizer
            .delete_custom_preset(&mut self.config.equalizer, name)
        {
            self.apply_equalizer_change(request, cx);
        }
    }

    fn apply_equalizer_change(&mut self, request: EqualizerSaveRequest, cx: &mut Context<Self>) {
        self.audio.set_equalizer(self.config.equalizer.clone());
        cx.spawn(async move |this, cx| {
            Timer::after(EQUALIZER_SAVE_DELAY).await;
            this.update(cx, |this, cx| {
                if !this.equalizer.complete_save(request) {
                    return;
                }
                if let Err(error) = config::save(&this.config) {
                    this.notify_error(t!(
                        "Equalizer save failed: %{error}",
                        error = format!("{error:#}")
                    ));
                }
                cx.notify();
            })?;
            Ok::<_, anyhow::Error>(())
        })
        .detach();
        cx.notify();
    }
}
