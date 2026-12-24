//! Screen fade/shake/pulse effects (`ScreenEffect.cpp`).

use crate::core::rng::Rng;
use crate::core::task::PhotoTask;
use crate::core::timer::Timer;
use crate::out::drawlist::{Blend, Recorder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenEffectType {
    FullFadeIn,
    Shake,
    ArcadeFadeOut,
    ArcadePulse,
    FullFadeOut,
    FullFadeHold,
    ArcadeFadeHold,
    ShakeEnvelope,
}

#[derive(Clone, Debug)]
pub struct ScreenEffect {
    pub effect_type: ScreenEffectType,
    pub overlay_alpha: i32,
    pub p0: i32,
    pub p1: i32,
    pub p2: i32,
    pub p3: i32,
    pub fade_release_requested: bool,
    pub timer: Timer,
    pub draw_priority: i32,
    pub done: bool,
}

const SHAKE_CHOICE_COUNT: u32 = 3;
const HOLD_ALPHA: i32 = 128;
const RELEASE_FRAMES: i32 = 8;

fn horizontal_shake_offset(rng: &mut Rng, amount: f32) -> f32 {
    match rng.next_u32_in_range(SHAKE_CHOICE_COUNT) {
        0 => 0.0,
        1 => amount,
        _ => -amount,
    }
}

impl ScreenEffect {
    pub fn new(
        effect_type: ScreenEffectType,
        duration_frames: i32,
        primary_parameter: i32,
        secondary_parameter: i32,
        tertiary_parameter: i32,
        draw_priority: i32,
    ) -> Self {
        Self {
            effect_type,
            overlay_alpha: 0,
            p0: duration_frames,
            p1: primary_parameter,
            p2: secondary_parameter,
            p3: tertiary_parameter,
            fade_release_requested: false,
            timer: Timer::new(),
            draw_priority,
            done: false,
        }
    }

    /// Registers one of the eight original effect kinds. `duration` is the
    /// first integer parameter (the C++ `durationFrames` / `shakeEnvelopeAmplitude`
    /// union member depending on kind).
    pub fn register(
        effect_type: ScreenEffectType,
        duration_frames: i32,
        primary_parameter: i32,
        secondary_parameter: i32,
        tertiary_parameter: i32,
        draw_priority: i32,
    ) -> Self {
        let mut e = Self::new(
            effect_type,
            duration_frames,
            primary_parameter,
            secondary_parameter,
            tertiary_parameter,
            draw_priority,
        );
        e.timer.initialize();
        e
    }

    pub fn duration(&self) -> i32 {
        self.p0
    }

    pub fn raw_parameter0(&self) -> i32 {
        match self.effect_type {
            ScreenEffectType::FullFadeIn
            | ScreenEffectType::ArcadeFadeOut
            | ScreenEffectType::FullFadeOut
            | ScreenEffectType::FullFadeHold
            | ScreenEffectType::ArcadeFadeHold => self.p1,
            _ => self.p1,
        }
    }

    /// Advances the effect one frame. `task` gates shake effects and
    /// `playfield_shake` receives the (x, y) shake offsets.
    pub fn update(
        &mut self,
        rng: &mut Rng,
        task: &PhotoTask,
        playfield_shake: &mut (f32, f32),
        screen_effect_counter: i32,
    ) {
        if self.done {
            return;
        }
        match self.effect_type {
            ScreenEffectType::FullFadeIn => {
                let duration = self.p0;
                if duration != 0 {
                    self.overlay_alpha = (255.0
                        - (f32::from(self.timer.current as i16) * 255.0 / duration as f32))
                        as i32;
                    if self.overlay_alpha < 0 {
                        self.overlay_alpha = 0;
                    }
                }
                if self.timer.current >= duration {
                    self.done = true;
                } else {
                    self.timer.tick();
                }
            }
            ScreenEffectType::FullFadeOut | ScreenEffectType::ArcadeFadeOut => {
                if screen_effect_counter != 0 {
                    self.done = true;
                    return;
                }
                let duration = self.p0;
                if duration == 0 {
                    self.done = true;
                    return;
                }
                self.timer.tick();
                self.overlay_alpha =
                    (self.timer.current as f32 * 255.0 / duration as f32) as i32;
                if self.overlay_alpha < 0 {
                    self.overlay_alpha = 0;
                }
                if self.timer.current >= duration {
                    self.done = true;
                }
            }
            ScreenEffectType::FullFadeHold | ScreenEffectType::ArcadeFadeHold => {
                let duration = self.p0;
                if !self.fade_release_requested {
                    if duration != 0 && self.timer.current <= duration {
                        self.overlay_alpha = (self.timer.current as f32 * HOLD_ALPHA as f32
                            / duration as f32) as i32;
                    }
                } else if self.timer.current <= RELEASE_FRAMES {
                    self.overlay_alpha = HOLD_ALPHA
                        - (self.timer.current as f32 * HOLD_ALPHA as f32
                            / RELEASE_FRAMES as f32) as i32;
                } else {
                    self.done = true;
                    return;
                }
                self.timer.tick();
            }
            ScreenEffectType::ArcadePulse => {
                let alpha = ((self.p2 as u32) >> 24) & 0xff;
                if screen_effect_counter != 0 {
                    self.done = true;
                    return;
                }
                let fade_frames = self.p0;
                if self.timer.current < fade_frames {
                    self.overlay_alpha = alpha as i32
                        - (self.timer.current as f32 * alpha as f32 / fade_frames as f32) as i32;
                    if self.overlay_alpha < 0 {
                        self.overlay_alpha = 0;
                    }
                } else {
                    self.overlay_alpha = 0;
                    self.p1 -= 1;
                    if self.p1 <= 0 {
                        self.done = true;
                        return;
                    }
                    self.timer.set_current(0);
                }
                self.timer.tick();
            }
            ScreenEffectType::Shake => {
                if screen_effect_counter != 0 {
                    self.done = true;
                    return;
                }
                if task.capture_active
                    || task.gameplay_load_active
                    || task.captured_photo_active
                    || task.result_screen_active
                    || task.player_death_transition_complete
                    || task.photo_limit_transition_complete
                {
                    return;
                }
                self.timer.tick();
                if self.timer.current >= self.p0 {
                    self.done = true;
                    return;
                }
                let mut amount = (self.p2 - self.p1) as f32 * self.timer.current as f32;
                amount /= self.p0 as f32;
                amount += self.p1 as f32;
                playfield_shake.0 = horizontal_shake_offset(rng, amount);
                playfield_shake.1 = horizontal_shake_offset(rng, amount);
            }
            ScreenEffectType::ShakeEnvelope => {
                if screen_effect_counter != 0 {
                    self.done = true;
                    return;
                }
                if task.capture_active
                    || task.gameplay_load_active
                    || task.captured_photo_active
                    || task.result_screen_active
                    || task.player_death_transition_complete
                    || task.photo_limit_transition_complete
                {
                    return;
                }
                self.timer.tick();
                let ramp_up = self.p1;
                let hold = self.p2;
                let ramp_down = self.p3;
                let t = self.timer.current;
                let factor = if t < ramp_up {
                    t as f32 / ramp_up.max(1) as f32
                } else if t < ramp_up + hold {
                    1.0
                } else if t < ramp_up + hold + ramp_down {
                    (ramp_up + hold + ramp_down - t) as f32 / ramp_down.max(1) as f32
                } else {
                    self.done = true;
                    return;
                };
                let amount = self.p0 as f32 * factor;
                playfield_shake.0 = horizontal_shake_offset(rng, amount);
                playfield_shake.1 = horizontal_shake_offset(rng, amount);
            }
        }
    }

    pub fn draw(&self, rec: &mut Recorder) {
        let alpha = (self.overlay_alpha.clamp(0, 255) as u32) << 24;
        match self.effect_type {
            ScreenEffectType::FullFadeIn
            | ScreenEffectType::FullFadeOut
            | ScreenEffectType::FullFadeHold => {
                let color = self.union_color(alpha | (self.raw_parameter0() as u32 & 0x00ff_ffff));
                rec.draw_rect(
                    crate::out::drawlist::Rect::new(0.0, 0.0, 640.0, 480.0),
                    bgra(color),
                    Blend::Alpha,
                );
            }
            ScreenEffectType::ArcadeFadeOut | ScreenEffectType::ArcadeFadeHold => {
                let color = self.union_color(alpha | (self.raw_parameter0() as u32 & 0x00ff_ffff));
                rec.draw_rect(
                    crate::out::drawlist::Rect::new(32.0, 16.0, 384.0, 448.0),
                    bgra(color),
                    Blend::Alpha,
                );
            }
            ScreenEffectType::ArcadePulse => {
                let mask = (self.p2 as u32 & 0x00ff_ffff) | alpha;
                rec.draw_rect(
                    crate::out::drawlist::Rect::new(128.0, 16.0, 384.0, 448.0),
                    bgra(mask),
                    Blend::Alpha,
                );
            }
            ScreenEffectType::Shake | ScreenEffectType::ShakeEnvelope => {}
        }
    }

    fn union_color(&self, color: u32) -> u32 {
        // DrawFullFade/DrawPartialFade OR alpha into the raw parameter.
        color
    }
}

fn bgra(color: u32) -> [u8; 4] {
    let r = (color >> 16) as u8;
    let g = (color >> 8) as u8;
    let b = color as u8;
    let a = (color >> 24) as u8;
    [b, g, r, a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_out_advances_and_completes() {
        let mut e = ScreenEffect::register(ScreenEffectType::FullFadeOut, 10, 0, 0, 0, 0);
        let mut rng = Rng::seeded(1);
        let task = PhotoTask::new();
        let mut shake = (0.0, 0.0);
        for _ in 0..9 {
            e.update(&mut rng, &task, &mut shake, 0);
        }
        assert!(!e.done);
        assert!(e.overlay_alpha > 200);
        e.update(&mut rng, &task, &mut shake, 0);
        assert!(e.done);
    }

    #[test]
    fn hold_fades_out_after_release() {
        let mut e = ScreenEffect::register(ScreenEffectType::FullFadeHold, 10, 0, 0, 0, 0);
        let mut rng = Rng::seeded(1);
        let task = PhotoTask::new();
        let mut shake = (0.0, 0.0);
        for _ in 0..12 {
            e.update(&mut rng, &task, &mut shake, 0);
        }
        assert_eq!(e.overlay_alpha, HOLD_ALPHA);
        e.fade_release_requested = true;
        for _ in 0..10 {
            e.update(&mut rng, &task, &mut shake, 0);
        }
        assert!(e.done);
    }
}
