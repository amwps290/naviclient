//! Canonical equalizer edits and single-use debounced persistence requests.

use std::time::Duration;

use crate::models::{CustomEqPreset, EqSettings};

pub(in crate::app) const EQUALIZER_SAVE_DELAY: Duration = Duration::from_millis(500);
pub(in crate::app) const MAX_CUSTOM_EQ_PRESETS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct EqualizerSaveRequest(u64);

#[derive(Default)]
pub(in crate::app) struct EqualizerState {
    save_generation: u64,
    pending_save: Option<EqualizerSaveRequest>,
    slider_anim_generation: u64,
    animated_slider_frame: Option<(f32, [f32; 10])>,
}

impl EqualizerState {
    pub(in crate::app) fn begin_slider_animation(
        &mut self,
        initial_preamp: f32,
        initial_gains: [f32; 10],
    ) -> u64 {
        self.slider_anim_generation = self.slider_anim_generation.wrapping_add(1);
        self.animated_slider_frame = Some((initial_preamp, initial_gains));
        self.slider_anim_generation
    }

    pub(in crate::app) fn is_slider_animation_active(&self, generation: u64) -> bool {
        self.slider_anim_generation == generation && self.animated_slider_frame.is_some()
    }

    pub(in crate::app) fn set_animated_slider_frame(
        &mut self,
        generation: u64,
        preamp: f32,
        gains: [f32; 10],
    ) -> bool {
        if self.slider_anim_generation != generation {
            return false;
        }
        self.animated_slider_frame = Some((preamp, gains));
        true
    }

    pub(in crate::app) fn finish_slider_animation(&mut self, generation: u64) {
        if self.slider_anim_generation == generation {
            self.animated_slider_frame = None;
        }
    }

    pub(in crate::app) fn cancel_slider_animation(&mut self) {
        self.slider_anim_generation = self.slider_anim_generation.wrapping_add(1);
        self.animated_slider_frame = None;
    }

    pub(in crate::app) fn matches_animated_preamp(&self, value: f32) -> bool {
        self.animated_slider_frame
            .is_some_and(|(preamp, _)| (preamp - value).abs() < 0.005)
    }

    pub(in crate::app) fn matches_animated_band(&self, band: usize, value: f32) -> bool {
        self.animated_slider_frame
            .and_then(|(_, gains)| gains.get(band).copied())
            .is_some_and(|gain| (gain - value).abs() < 0.005)
    }
    pub(in crate::app) fn set_band(
        &mut self,
        settings: &mut EqSettings,
        band: usize,
        gain_db: f32,
    ) -> Option<EqualizerSaveRequest> {
        let mut updated = settings.clone();
        *updated.gains_db.get_mut(band)? = gain_db;
        updated.enabled = true;
        self.apply(settings, updated)
    }

    pub(in crate::app) fn set_preamp(
        &mut self,
        settings: &mut EqSettings,
        preamp_db: f32,
    ) -> Option<EqualizerSaveRequest> {
        let mut updated = settings.clone();
        updated.preamp_db = preamp_db;
        updated.enabled = true;
        self.apply(settings, updated)
    }

    pub(in crate::app) fn set_enabled(
        &mut self,
        settings: &mut EqSettings,
        enabled: bool,
    ) -> Option<EqualizerSaveRequest> {
        let mut updated = settings.clone();
        updated.enabled = enabled;
        self.apply(settings, updated)
    }

    #[cfg(test)]
    pub(in crate::app) fn set_preset(
        &mut self,
        settings: &mut EqSettings,
        gains_db: [f32; 10],
    ) -> Option<EqualizerSaveRequest> {
        self.set_preset_with_preamp(settings, 0.0, gains_db)
    }

    pub(in crate::app) fn set_preset_with_preamp(
        &mut self,
        settings: &mut EqSettings,
        preamp_db: f32,
        gains_db: [f32; 10],
    ) -> Option<EqualizerSaveRequest> {
        let mut updated = settings.clone();
        updated.enabled = true;
        updated.preamp_db = preamp_db;
        updated.gains_db = gains_db;
        self.apply(settings, updated)
    }

    pub(in crate::app) fn save_custom_preset(
        &mut self,
        settings: &mut EqSettings,
        name: &str,
    ) -> Option<EqualizerSaveRequest> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut updated = settings.clone();
        let entry = CustomEqPreset {
            name: trimmed.to_string(),
            preamp_db: updated.preamp_db,
            gains_db: updated.gains_db,
        };
        if let Some(existing) = updated
            .custom_presets
            .iter_mut()
            .find(|preset| preset.name.eq_ignore_ascii_case(trimmed))
        {
            *existing = entry;
        } else if updated.custom_presets.len() < MAX_CUSTOM_EQ_PRESETS {
            updated.custom_presets.push(entry);
        } else {
            return None;
        }
        self.apply(settings, updated)
    }

    pub(in crate::app) fn delete_custom_preset(
        &mut self,
        settings: &mut EqSettings,
        name: &str,
    ) -> Option<EqualizerSaveRequest> {
        let mut updated = settings.clone();
        let before = updated.custom_presets.len();
        updated.custom_presets.retain(|preset| preset.name != name);
        if updated.custom_presets.len() == before {
            return None;
        }
        self.apply(settings, updated)
    }

    /// Config owns the settings; changes produce a save request only after normalization.
    fn apply(
        &mut self,
        settings: &mut EqSettings,
        mut updated: EqSettings,
    ) -> Option<EqualizerSaveRequest> {
        updated.clamp_gains();
        if *settings == updated {
            return None;
        }
        *settings = updated;
        self.save_generation = self.save_generation.wrapping_add(1);
        let request = EqualizerSaveRequest(self.save_generation);
        self.pending_save = Some(request);
        Some(request)
    }

    pub(in crate::app) fn complete_save(&mut self, request: EqualizerSaveRequest) -> bool {
        if self.pending_save != Some(request) {
            return false;
        }
        self.pending_save = None;
        true
    }
}

#[cfg(test)]
mod tests;
