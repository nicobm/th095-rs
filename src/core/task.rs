//! Shared task flags / countdown / stage timer (`PhotoGameTask`).

use crate::core::input::{DEMO_INTERRUPT, InputBinding};
use crate::core::timer::Timer;
use crate::formats::replay::Replay;

pub const PHOTO_FRAMES_PER_SECOND: i32 = 60;
pub const PHOTO_TIMEOUT_WARNING_SECONDS: i32 = 10;
pub const PHOTO_TIMEOUT_URGENT_SECONDS: i32 = 5;

pub const PHOTO_HUD_DIMMED_Y: f32 = 64.0;
pub const PHOTO_HUD_OPAQUE_Y: f32 = 128.0;

#[derive(Clone, Debug)]
pub struct PhotoTask {
    pub stage_timer: Timer,
    pub capture_active: bool,
    pub captured_photo_active: bool,
    pub gameplay_load_active: bool,
    pub gameplay_load_failed: bool,
    pub result_screen_active: bool,
    pub player_death_transition_complete: bool,
    pub photo_limit_transition_complete: bool,
    pub reset_fps_sample: bool,
    pub photo_sound_suppressed: bool,
    pub photo_transition_active: bool,
    pub best_shot_index: i32,
    pub completion_hud_enabled: bool,
    pub completion_timer: Timer,
    pub score: i32,
    pub replay_mode: ReplayMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayMode {
    Record,
    Playback,
    LoadOnly,
}

impl Default for PhotoTask {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoTask {
    pub fn new() -> Self {
        Self {
            stage_timer: Timer::new(),
            capture_active: false,
            captured_photo_active: false,
            gameplay_load_active: false,
            gameplay_load_failed: false,
            result_screen_active: false,
            player_death_transition_complete: false,
            photo_limit_transition_complete: false,
            reset_fps_sample: false,
            photo_sound_suppressed: false,
            photo_transition_active: false,
            best_shot_index: 0,
            completion_hud_enabled: false,
            completion_timer: Timer::new(),
            score: 0,
            replay_mode: ReplayMode::Record,
        }
    }

    pub fn clear_transition_flags(&mut self) {
        self.position_callback_for_test();
    }

    pub fn position_callback_for_test(&mut self) {}

    /// `PhotoGameTask::Update`: the countdown decrement and timeout sounds.
    /// Returns `Some(false)` for warning sound, `Some(true)` for urgent sound.
    pub fn update(&mut self, input: &InputBinding, replay_from_archive: bool) -> Option<bool> {
        if self.gameplay_load_failed {
            return None;
        }
        if self.gameplay_load_active {
            self.reset_fps_sample = true;
            return None;
        }
        if !replay_from_archive
            && (input.current & DEMO_INTERRUPT != 0
                || self.result_screen_active
                || self.player_death_transition_complete
                || self.photo_limit_transition_complete)
        {
            // The app observes this request and returns to the front end.
        }
        if self.result_screen_active
            || self.player_death_transition_complete
            || self.photo_limit_transition_complete
        {
            return None;
        }
        let mut sound = None;
        if self.completion_timer.current > 0 {
            let old_second = self.completion_timer.current / PHOTO_FRAMES_PER_SECOND;
            self.completion_timer.decrement(1);
            let new_second = self.completion_timer.current / PHOTO_FRAMES_PER_SECOND;
            if self.completion_timer.current <= 0 {
                self.completion_timer.current = 0;
                self.completion_timer.subframe = 0.0;
            }
            if new_second <= PHOTO_TIMEOUT_URGENT_SECONDS && old_second != new_second {
                sound = Some(true);
            } else if new_second <= PHOTO_TIMEOUT_WARNING_SECONDS && old_second != new_second {
                sound = Some(false);
            }
        }
        self.stage_timer.tick();
        sound
    }

    pub fn set_completion(&mut self, frames: i32) {
        self.completion_hud_enabled = frames > 0;
        self.completion_timer.set_current(frames);
    }

    pub fn replay_note(&self) -> ReplayMode {
        self.replay_mode
    }
}

pub fn _replay_mode_type(_: &Replay) -> ReplayMode {
    ReplayMode::Playback
}
