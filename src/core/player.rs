//! `PhotoGame.cpp`, `PhotoCamera.cpp`, `PhotoCamera.hpp`: Aya, the
//! viewfinder/camera, movement, collision and charge mechanics.

use crate::core::anm::{
    AnmManager, AnmVm, F_DRAW_ENABLED, LoadedId,
};
use crate::core::fmath;
use crate::core::input::*;
use crate::core::sound::SoundQueue;
use crate::core::task::PhotoTask;
use crate::core::timer::{Timer, anm_game_speed, set_anm_game_speed};
use crate::core::types::{Float3, Matrix};
use crate::formats::sht::PhotoSht;
use crate::out::drawlist::Recorder;

// Playfield limits (`Playfield.hpp`).
pub const PLAYFIELD_HALF_WIDTH: f32 = 192.0;
pub const PLAYFIELD_WIDTH: f32 = 384.0;
pub const PLAYFIELD_HEIGHT: f32 = 448.0;
pub const PLAYFIELD_MOVE_LIMIT_X: f32 = 184.0;
pub const PLAYFIELD_MOVE_LIMIT_TOP: f32 = 32.0;
pub const PLAYFIELD_MOVE_LIMIT_BOTTOM: f32 = 436.0;
pub const PLAYFIELD_SCREEN_LEFT: i32 = 128;
pub const PLAYFIELD_SCREEN_TOP: i32 = 16;
pub const PLAYFIELD_SCREEN_RIGHT: i32 = 512;
pub const PLAYFIELD_SCREEN_BOTTOM: i32 = 464;

pub const PHOTO_CAMERA_INITIAL_CHARGE: f32 = 0.5;
pub const PHOTO_VIEWFINDER_SPEED: f32 = 3.3;
pub const PHOTO_VIEWFINDER_DIAGONAL_SPEED: f32 = 2.333_474_9;
pub const PHOTO_VIEWFINDER_BASE_WIDTH: f32 = 96.0;
pub const PHOTO_VIEWFINDER_CHARGE_GROWTH: f32 = 160.0;
pub const PHOTO_VIEWFINDER_ASPECT: f32 = 0.75;
pub const PHOTO_VIEWFINDER_FULL_WIDTH: f32 = 256.0;
pub const PHOTO_VIEWFINDER_FULL_HEIGHT: f32 = 192.0;
pub const PHOTO_TRACKING_TURN_EASE: f32 = 0.04;
pub const PHOTO_TRACKING_POSITION_EASE: f32 = 0.4;
pub const PHOTO_TRACKING_STILL_DISTANCE_SQUARED: f32 = 0.1;
pub const PHOTO_CHARGE_RAMP_FRAMES: f32 = 60.0;
pub const PHOTO_CHARGE_RAMP_DIVISOR: f32 = 800.0;
pub const PHOTO_CHARGE_BASE_RATE: f32 = 0.000_625;
pub const PHOTO_CHARGE_CRUISE_RATE: f32 = 0.001_875;
pub const PHOTO_FOCUS_BASE_RATE: f32 = 0.001_25;
pub const PHOTO_FOCUS_CRUISE_RATE: f32 = 0.005;
pub const PHOTO_SLOWMO_CHARGE: f32 = 0.35;
pub const PHOTO_SLOWMO_MIN_SPEED: f32 = 0.25;
pub const PHOTO_CHARGE_METER_SCALE: f32 = 2.0;
pub const PHOTO_FOCUS_RAMP_GAIN: f32 = 3.0;
pub const PHOTO_TRACKING_RADIUS_LEAD: f32 = 2.0;
pub const PHOTO_AIM_SECTOR_ANGLE: f32 = fmath::PI / 4.0;
pub const PHOTO_SLOWMO_MIX_COLOR: u32 = 0x6040_4040;
pub const PHOTO_SLOWMO_TINT_BASE: u8 = 0x40;
pub const PHOTO_SLOWMO_TINT_RANGE: f32 = 64.0;

pub const PHOTO_FOCUS_DELAY_FRAMES: i32 = 5;
pub const PHOTO_FOCUS_PARTICLE_FRAMES: i32 = 60;
pub const PHOTO_FOCUS_RAMP_FRAMES: i32 = 70;
pub const PHOTO_CAMERA_READY_FRAMES: i32 = 60;
pub const PHOTO_AIM_RELEASE_FRAMES: i32 = 4;
pub const PHOTO_CHARGE_DRAIN_DELAY: i32 = 4;
pub const PHOTO_CHARGE_DRAIN_FRAMES: i32 = 42;
pub const PHOTO_CAPTURED_FRAMES: i32 = 60;
pub const PHOTO_RECOVERY_FRAMES: i32 = 20;
pub const PHOTO_SCORE_STEP: i32 = 10;
pub const PHOTO_NEARBY_BULLET_RADIUS: f32 = 22.0;
pub const PHOTO_TARGET_MARKER_SIZE: f32 = 8.0;
pub const PHOTO_NO_TARGET_DISTANCE: f32 = 999.0;
pub const PHOTO_ENEMY_CLOSE_DISTANCE: f32 = 8.0;
pub const PHOTO_ENEMY_FAR_DISTANCE: f32 = 96.0;
pub const PHOTO_ENEMY_CLOSE_MULTIPLIER: f32 = 2.0;
pub const PHOTO_ENEMY_FAR_MULTIPLIER: f32 = 1.2;
pub const PHOTO_ENEMY_DISTANCE_BONUS_SPAN: f32 = 0.8;
pub const PHOTO_BOSS_BONUS_SPAN: f32 = 0.3;
pub const PHOTO_BOSS_FULL_RATE: f32 = 0.8;
pub const PHOTO_BOSS_FULL_MULTIPLIER: f32 = 1.5;
pub const PHOTO_BOSS_BASE_MULTIPLIER: f32 = 1.2;
pub const PHOTO_TWO_SHOT_MULTIPLIER: f32 = 1.5;
pub const PHOTO_SELF_SHOT_MULTIPLIER: f32 = 1.2;
pub const PHOTO_FASTEST_BULLET_SPEED: f32 = 6.0;
pub const PHOTO_FAST_BULLET_SPEED: f32 = 2.0;
pub const PHOTO_SPEED_BONUS_GAIN: f32 = 4.0;
pub const PHOTO_SPEED_BONUS_RANGE: f32 = 4.0;
pub const PHOTO_SELF_SHOT_CORE_SIZE: f32 = 16.0;

pub const PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS: f32 = 56.0;
pub const PHOTO_CAMERA_CHARGE_UI_BELOW_FULL: i32 = 0;
pub const PHOTO_CAMERA_CHARGE_UI_FULL: i32 = 1;
pub const PHOTO_CAMERA_CHARGE_UI_INITIAL: i32 = 2;
pub const PHOTO_VERDICT_FRAME: i32 = 20;
pub const PHOTO_VIEWFINDER_X_LIMIT: f32 = 176.0;
pub const PHOTO_VIEWFINDER_MIN_Y: f32 = 16.0;
pub const PHOTO_VIEWFINDER_MAX_Y: f32 = 432.0;

pub const PHOTO_CAMERA_TARGET_RADIUS_LIMIT: f32 = 88.0;
pub const PHOTO_CAMERA_RADIUS_STEP_IN_THRESHOLD: f32 = 48.0;
pub const PHOTO_CAMERA_RADIUS_STEP_OUT_THRESHOLD: f32 = 44.0;
pub const PHOTO_CAMERA_NO_TARGET_LEAD: f32 = 64.0;
pub const PHOTO_CAMERA_VIEWFINDER_X_LIMIT: f32 = 176.0;
pub const PHOTO_CAMERA_VIEWFINDER_MIN_Y: f32 = 16.0;
pub const PHOTO_CAMERA_VIEWFINDER_MAX_Y: f32 = 432.0;

// Camera modes.
pub const PHOTO_CAMERA_TRACKING: i32 = 0;
pub const PHOTO_CAMERA_CHARGING: i32 = 1;
pub const PHOTO_CAMERA_CAPTURED: i32 = 2;
pub const PHOTO_CAMERA_RECOVERING: i32 = 3;
pub const PHOTO_CAMERA_DISABLED: i32 = 4;

// Player modes.
pub const PHOTO_PLAYER_MODE_ENTERING: i32 = 0;
pub const PHOTO_PLAYER_MODE_ACTIVE: i32 = 1;
pub const PHOTO_PLAYER_MODE_DEATH_TRANSITION: i32 = 2;
pub const PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION: i32 = 3;

// Movement directions.
pub const PHOTO_PLAYER_DIRECTION_NONE: i32 = 0;
pub const PHOTO_PLAYER_DIRECTION_UP: i32 = 1;
pub const PHOTO_PLAYER_DIRECTION_DOWN: i32 = 2;
pub const PHOTO_PLAYER_DIRECTION_LEFT: i32 = 3;
pub const PHOTO_PLAYER_DIRECTION_RIGHT: i32 = 4;
pub const PHOTO_PLAYER_DIRECTION_UP_LEFT: i32 = 5;
pub const PHOTO_PLAYER_DIRECTION_UP_RIGHT: i32 = 6;
pub const PHOTO_PLAYER_DIRECTION_DOWN_LEFT: i32 = 7;
pub const PHOTO_PLAYER_DIRECTION_DOWN_RIGHT: i32 = 8;

// Camera tracking modes.
pub const PHOTO_PLAYER_CAMERA_TRACKING_FREE: i32 = 0;
pub const PHOTO_PLAYER_CAMERA_TRACKING_TARGET: i32 = 1;
pub const PHOTO_PLAYER_CAMERA_TRACKING_TARGET_SLOW: i32 = 2;

pub const PHOTO_PLAYER_START_Y: f32 = 400.0;
pub const PHOTO_PLAYER_ENTRY_DISTANCE: f32 = 80.0;
pub const PHOTO_PLAYER_ENTRY_START_Y: f32 = 480.0;
pub const PHOTO_PLAYER_BOUNDS_HALF_DEPTH: f32 = 5.0;
pub const PHOTO_PLAYER_AIMING_SPEED_RATE: f32 = 0.22;
pub const PHOTO_PLAYER_POSITION_STEPS: f32 = 100.0;
pub const PHOTO_PLAYER_DEATH_GAME_SPEED: f32 = 0.5;
pub const PHOTO_PLAYER_ENTRY_FRAMES: i32 = 60;
pub const PHOTO_PLAYER_DEATH_PARTICLE_COUNT: i32 = 32;
pub const PHOTO_PLAYER_DEATH_TRANSITION_FRAMES: i32 = 30;
pub const PHOTO_LIMIT_RESET_ENEMIES_FRAME: i32 = 4;
pub const PHOTO_LIMIT_CLEAR_BULLETS_FRAME: i32 = 15;
pub const PHOTO_LIMIT_FINISH_FRAME: i32 = 30;

// Photo scripts in player.anm (slot 7).
pub const PHOTO_PLAYER_SCRIPT_IDLE: i32 = 0;
pub const PHOTO_PLAYER_SCRIPT_MOVE_LEFT: i32 = 1;
pub const PHOTO_PLAYER_SCRIPT_RETURN_FROM_LEFT: i32 = 2;
pub const PHOTO_PLAYER_SCRIPT_MOVE_RIGHT: i32 = 3;
pub const PHOTO_PLAYER_SCRIPT_RETURN_FROM_RIGHT: i32 = 4;
pub const PHOTO_PLAYER_SCRIPT_AIM_CAMERA: i32 = 5;
pub const PHOTO_PLAYER_SPRITE_AIM_POSITIVE_X: i32 = 0x18;

// Photo scripts in photo.anm (slot 9).
pub const PHOTO_ANM_SCRIPT_TRACKING_FRAME: i32 = 0x16;
pub const PHOTO_ANM_SCRIPT_TRACKING_COMPANION: i32 = 0x17;
pub const PHOTO_ANM_SCRIPT_BOTTOM_LEFT_CORNER: i32 = 0x18;
pub const PHOTO_ANM_SCRIPT_TOP_LEFT_CORNER: i32 = 0x19;
pub const PHOTO_ANM_SCRIPT_TOP_RIGHT_CORNER: i32 = 0x1a;
pub const PHOTO_ANM_SCRIPT_BOTTOM_RIGHT_CORNER: i32 = 0x1b;
pub const PHOTO_ANM_SCRIPT_VIEWFINDER_CENTER: i32 = 0x1c;
pub const PHOTO_ANM_SCRIPT_CAPTURE_SCORE_DIGIT: i32 = 0x1e;
pub const PHOTO_ANM_SCRIPT_FULL_CHARGE: i32 = 0x1f;
pub const PHOTO_ANM_SCRIPT_BELOW_FULL_CHARGE: i32 = 0x20;
pub const PHOTO_ANM_SCRIPT_PHOTO_ACCEPTED: i32 = 0x21;
pub const PHOTO_ANM_SCRIPT_PHOTO_REJECTED: i32 = 0x22;
pub const PHOTO_ANM_SCRIPT_SCORE_BREAKDOWN: i32 = 0x23;
pub const PHOTO_ANM_SCRIPT_CHARGE_GLYPH: i32 = 0x24;
pub const PHOTO_ANM_SCRIPT_MASK_DARK_PLATE: i32 = 0x25;
pub const PHOTO_ANM_SCRIPT_MASK_SCROLL_GRAIN: i32 = 0x26;
pub const PHOTO_ANM_SCRIPT_MASK_MIRRORED_GRAIN: i32 = 0x27;
pub const PHOTO_ANM_SCRIPT_CHARGE_GLYPH_ATTR: i32 = 0x25;

pub const PHOTO_ANM_SPRITE_DIGIT_ZERO: i32 = 0x0f;
pub const PHOTO_ANM_SPRITE_CHARGE_SUFFIX: i32 = 0x19;

// Photo scripts in bullet.anm (slot 6).
pub const BULLET_ANM_SCRIPT_PLAYER_AIM_EFFECT: i32 = 0x11f;
pub const BULLET_ANM_SCRIPT_PLAYER_DEATH_EFFECT: i32 = 0x121;
pub const BULLET_ANM_SCRIPT_DEATH_PARTICLE: i32 = 0x122;
pub const BULLET_ANM_SCRIPT_FOCUS_CHARGE_PARTICLE: i32 = 0x124;

pub const PHOTO_TRACKING_DISMISS: i16 = 1;
pub const PHOTO_TRACKING_FULL_CHARGE: i16 = 2;
pub const PHOTO_TRACKING_BELOW_FULL_CHARGE: i16 = 3;
pub const PHOTO_TRACKING_FIRST_CAPTURE_FRAME: i16 = 5;
pub const PHOTO_CHARGE_GLYPH_FULL: i16 = 2;
pub const PHOTO_CHARGE_GLYPH_BELOW_FULL: i16 = 3;
pub const PHOTO_CAPTURE_DISPLAY_PULSE: i16 = 2;
pub const PHOTO_CAPTURE_DISPLAY_RESTORE: i16 = 3;
pub const PHOTO_TARGET_ACQUIRED: i16 = 2;
pub const PHOTO_TARGET_LOST: i16 = 3;

pub const PHOTO_CAMERA_GLYPH_HUNDREDS: usize = 0;
pub const PHOTO_CAMERA_GLYPH_TENS: usize = 1;
pub const PHOTO_CAMERA_GLYPH_ONES: usize = 2;
pub const PHOTO_CAMERA_GLYPH_SUFFIX: usize = 3;
pub const PHOTO_CAMERA_GLYPH_COUNT: usize = 4;
pub const PHOTO_CAMERA_GLYPH_ADVANCE: f32 = 9.0;
pub const PHOTO_CAMERA_GLYPH_Y: f32 = -12.0;

pub const PHOTO_PLAYER_POSITION_HISTORY_COUNT: usize = 16;

pub fn photo_to_screen(position: Float3) -> Float3 {
    Float3::new(
        position.x + 128.0 + 192.0,
        position.y + 16.0,
        position.z,
    )
}

#[derive(Clone, Debug)]
pub struct PhotoCameraState {
    pub mode: i32,
    pub tracking_goal: Float3,
    pub vm_ids: [u32; 11],
    pub viewfinder_vms: [AnmVm; PHOTO_CAMERA_GLYPH_COUNT],
    pub tracking_radius: f32,
    pub tracking_angle: f32,
    pub previous_tracking_origin: Float3,
    pub charge: f32,
    pub mode_timer: Timer,
    pub charge_timer: Timer,
    pub camera_age_timer: Timer,
    pub photo_index: i32,
    pub photos_taken: i32,
    pub photo_limit: i32,
    pub scoring_target_photographed: bool,
    pub focused: bool,
    pub target_frame_active: bool,
    pub charge_ui_state: u8,
    pub charge_effect_active: bool,
    pub target_sound_played: bool,
    pub focus_charge_frames: i32,
    pub aim_released_frames: i32,
    pub capture_requested: i32,
    pub viewfinder_position: Float3,
    pub viewfinder_size: Float3,
}

impl Default for PhotoCameraState {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoCameraState {
    pub fn new() -> Self {
        Self {
            mode: PHOTO_CAMERA_TRACKING,
            tracking_goal: Float3::ZERO,
            vm_ids: [0; 11],
            viewfinder_vms: std::array::from_fn(|_| AnmVm::default()),
            tracking_radius: PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS as f32,
            tracking_angle: 0.0,
            previous_tracking_origin: Float3::ZERO,
            charge: 0.0,
            mode_timer: Timer::new(),
            charge_timer: Timer::new(),
            camera_age_timer: Timer::new(),
            photo_index: 0,
            photos_taken: 0,
            photo_limit: 0,
            scoring_target_photographed: false,
            focused: false,
            target_frame_active: false,
            charge_ui_state: 2,
            charge_effect_active: false,
            target_sound_played: false,
            focus_charge_frames: 0,
            aim_released_frames: 0,
            capture_requested: 0,
            viewfinder_position: Float3::ZERO,
            viewfinder_size: Float3::ZERO,
        }
    }

    /// `PhotoCameraState::Initialize` (from `PhotoGame.cpp`).
    pub fn initialize(
        &mut self,
        bundle: &mut AnmManager,
        photo_anm: LoadedId,
        _bullet_anm: LoadedId,
    ) {
        let mut fresh = Self::new();
        fresh.vm_ids[0] = bundle.create_vm_variant0(
            photo_anm,
            PHOTO_ANM_SCRIPT_TRACKING_FRAME,
            0,
        );
        fresh.vm_ids[1] = bundle.create_vm_variant0(
            photo_anm,
            PHOTO_ANM_SCRIPT_TRACKING_COMPANION,
            0,
        );
        fresh.viewfinder_position = Float3::new(0.0, PHOTO_PLAYER_START_Y, 0.0);
        fresh.charge = PHOTO_CAMERA_INITIAL_CHARGE;
        fresh.photo_limit = 0;
        fresh.charge_ui_state = 2;
        fresh.capture_requested = 1;
        fresh.tracking_radius = PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS;

        for vm in &mut fresh.viewfinder_vms {
            bundle.initialize_vm_ref(vm, photo_anm, PHOTO_ANM_SCRIPT_CHARGE_GLYPH);
        }
        bundle.set_sprite(
            &mut fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_HUNDREDS],
            PHOTO_ANM_SPRITE_DIGIT_ZERO + 1,
        );
        bundle.set_sprite(
            &mut fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_TENS],
            PHOTO_ANM_SPRITE_DIGIT_ZERO,
        );
        bundle.set_sprite(
            &mut fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_ONES],
            PHOTO_ANM_SPRITE_DIGIT_ZERO,
        );
        bundle.set_sprite(
            &mut fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_SUFFIX],
            PHOTO_ANM_SPRITE_CHARGE_SUFFIX,
        );
        fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_HUNDREDS].position =
            Float3::new(-4.0 * PHOTO_CAMERA_GLYPH_ADVANCE, PHOTO_CAMERA_GLYPH_Y, 0.0);
        fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_TENS].position =
            Float3::new(-3.0 * PHOTO_CAMERA_GLYPH_ADVANCE, PHOTO_CAMERA_GLYPH_Y, 0.0);
        fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_ONES].position =
            Float3::new(-2.0 * PHOTO_CAMERA_GLYPH_ADVANCE, PHOTO_CAMERA_GLYPH_Y, 0.0);
        fresh.viewfinder_vms[PHOTO_CAMERA_GLYPH_SUFFIX].position =
            Float3::new(-PHOTO_CAMERA_GLYPH_ADVANCE, PHOTO_CAMERA_GLYPH_Y, 0.0);
        fresh.tracking_angle = -fmath::PI / 2.0;
        *self = fresh;
    }

    pub fn get_photo_limit(&self) -> i32 {
        self.photo_limit
    }

    pub fn begin_capture(
        &mut self,
        bundle: &mut AnmManager,
        photo_anm: LoadedId,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) {
        if self.mode != PHOTO_CAMERA_TRACKING {
            return;
        }
        self.mode = PHOTO_CAMERA_CHARGING;
        self.mode_timer.initialize();
        self.target_sound_played = false;
        self.vm_ids[2] = bundle.create_vm_variant0(photo_anm, PHOTO_ANM_SCRIPT_BOTTOM_LEFT_CORNER, 0);
        self.vm_ids[3] = bundle.create_vm_variant0(photo_anm, PHOTO_ANM_SCRIPT_TOP_LEFT_CORNER, 0);
        self.vm_ids[4] = bundle.create_vm_variant0(photo_anm, PHOTO_ANM_SCRIPT_TOP_RIGHT_CORNER, 0);
        self.vm_ids[5] = bundle.create_vm_variant0(photo_anm, PHOTO_ANM_SCRIPT_BOTTOM_RIGHT_CORNER, 0);
        self.vm_ids[6] = bundle.create_vm_variant0(photo_anm, PHOTO_ANM_SCRIPT_VIEWFINDER_CENTER, 0);
        if self.vm_ids[9] != 0 {
            bundle.mark_for_deletion(self.vm_ids[9]);
            self.vm_ids[9] = 0;
        }
        if self.vm_ids[10] != 0 {
            bundle.mark_for_deletion(self.vm_ids[10]);
            self.vm_ids[10] = 0;
        }
        if !task.photo_sound_suppressed {
            sound.queue_effect(0x2c, 0); // SOUND_CAMERA_FOCUS
        }
    }

    pub fn update_viewfinder(&mut self, input: &InputBinding, bundle: &mut AnmManager) {
        let cur = input.current;
        let direction = if cur & UP_LEFT == UP_LEFT {
            5
        } else if cur & DOWN_LEFT == DOWN_LEFT {
            7
        } else if cur & UP_RIGHT == UP_RIGHT {
            6
        } else if cur & DOWN_RIGHT == DOWN_RIGHT {
            8
        } else if cur & DOWN != 0 {
            2
        } else if cur & UP != 0 {
            1
        } else if cur & LEFT != 0 {
            3
        } else if cur & RIGHT != 0 {
            4
        } else {
            0
        };
        let (x, y) = match direction {
            4 => (PHOTO_VIEWFINDER_SPEED, 0.0),
            3 => (-PHOTO_VIEWFINDER_SPEED, 0.0),
            1 => (0.0, -PHOTO_VIEWFINDER_SPEED),
            2 => (0.0, PHOTO_VIEWFINDER_SPEED),
            5 => (-PHOTO_VIEWFINDER_DIAGONAL_SPEED, -PHOTO_VIEWFINDER_DIAGONAL_SPEED),
            7 => (-PHOTO_VIEWFINDER_DIAGONAL_SPEED, PHOTO_VIEWFINDER_DIAGONAL_SPEED),
            6 => (PHOTO_VIEWFINDER_DIAGONAL_SPEED, -PHOTO_VIEWFINDER_DIAGONAL_SPEED),
            8 => (PHOTO_VIEWFINDER_DIAGONAL_SPEED, PHOTO_VIEWFINDER_DIAGONAL_SPEED),
            _ => (0.0, 0.0),
        };
        self.viewfinder_position.x += x;
        self.viewfinder_position.y += y;
        self.viewfinder_position.x = self
            .viewfinder_position
            .x
            .clamp(-PLAYFIELD_MOVE_LIMIT_X, PLAYFIELD_MOVE_LIMIT_X);
        self.viewfinder_position.y = self
            .viewfinder_position
            .y
            .clamp(PLAYFIELD_MOVE_LIMIT_TOP, PLAYFIELD_MOVE_LIMIT_BOTTOM);
        self.viewfinder_size.x = self.charge * PHOTO_VIEWFINDER_CHARGE_GROWTH + PHOTO_VIEWFINDER_BASE_WIDTH;
        self.viewfinder_size.y = (self.charge * PHOTO_VIEWFINDER_CHARGE_GROWTH + PHOTO_VIEWFINDER_BASE_WIDTH)
            * PHOTO_VIEWFINDER_ASPECT;
        self.viewfinder_size.z = 0.0;

        let screen = photo_to_screen(self.viewfinder_position);
        let half_w = self.viewfinder_size.x / 2.0;
        let half_h = self.viewfinder_size.y / 2.0;
        let corner = |x: f32, y: f32| Float3::new(x, y, 0.0);
        bundle.set_position(self.vm_ids[2], corner(screen.x - half_w, screen.y + half_h));
        bundle.set_position(self.vm_ids[3], corner(screen.x - half_w, screen.y - half_h));
        bundle.set_position(self.vm_ids[4], corner(screen.x + half_w, screen.y - half_h));
        bundle.set_position(self.vm_ids[5], corner(screen.x + half_w, screen.y + half_h));
        if let Some(vm) = bundle.get_vm_mut(self.vm_ids[6]) {
            vm.scale_y = self.charge * PHOTO_CHARGE_METER_SCALE;
            vm.scale_x = vm.scale_y;
        }
        bundle.set_position(self.vm_ids[6], photo_to_screen(self.viewfinder_position));
    }

    pub fn update_charge(
        &mut self,
        input: &InputBinding,
        bundle: &mut AnmManager,
        bullet_anm: LoadedId,
        player_position: Float3,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) {
        let current = input.current;
        let aim_pressed = current & AIM != 0;
        let photo_pressed = current & PHOTO != 0;
        if !self.focused {
            if self.charge < 1.0 {
                if photo_pressed && aim_pressed {
                    self.focus_charge_frames += 1;
                    if self.focus_charge_frames >= PHOTO_FOCUS_DELAY_FRAMES {
                        self.focused = true;
                        if !task.photo_sound_suppressed {
                            sound.queue_effect(0x2a, 0); // SOUND_FOCUS_CHARGE
                        }
                        self.charge_timer.initialize();
                        self.focus_charge(sound);
                        return;
                    }
                } else {
                    self.focus_charge_frames = 0;
                }
            }
            if !aim_pressed {
                self.aim_released_frames += 1;
                self.charge_effect_active = false;
            } else {
                self.aim_released_frames = 0;
            }
            self.normal_charge();
            return;
        }
        if task.photo_sound_suppressed {
            sound.queue_stop(0x2a); // SOUND_FOCUS_CHARGE
        }
        let advanced_even = self.camera_age_timer.current != self.camera_age_timer.previous
            && self.camera_age_timer.current % 2 == 0;
        if self.focus_charge_frames > PHOTO_FOCUS_PARTICLE_FRAMES || advanced_even {
            let _ = bundle.create_vm_at_world(
                bullet_anm,
                BULLET_ANM_SCRIPT_FOCUS_CHARGE_PARTICLE,
                player_position,
                0,
            );
        }
        self.focus_charge_frames += 1;
        self.charge_effect_active = true;
        self.aim_released_frames = 0;
        if !photo_pressed || !aim_pressed {
            self.focused = false;
            self.focus_charge_frames = 0;
            sound.queue_stop(0x2a); // SOUND_FOCUS_CHARGE
            self.normal_charge();
            return;
        }
        self.focus_charge(sound);
    }

    fn focus_charge(&mut self, sound: &mut SoundQueue) {
        let step = if self.focus_charge_frames < PHOTO_FOCUS_RAMP_FRAMES {
            ((self.focus_charge_frames as f32 * PHOTO_FOCUS_RAMP_GAIN
                / PHOTO_CHARGE_RAMP_DIVISOR)
                / PHOTO_FOCUS_RAMP_FRAMES as f32
                + PHOTO_FOCUS_BASE_RATE)
                * anm_game_speed()
        } else {
            PHOTO_FOCUS_CRUISE_RATE * anm_game_speed()
        };
        self.charge += step;
        if self.charge > 1.0 {
            self.charge = 1.0;
            self.focused = false;
            self.focus_charge_frames = 0;
            sound.queue_stop(0x2a); // SOUND_FOCUS_CHARGE
            self.normal_charge();
        }
    }

    fn normal_charge(&mut self) {
        let frame = self.charge_timer.subframe;
        let step = if frame < PHOTO_CHARGE_RAMP_FRAMES {
            ((frame / PHOTO_CHARGE_RAMP_DIVISOR) / PHOTO_CHARGE_RAMP_FRAMES
                + PHOTO_CHARGE_BASE_RATE)
                * anm_game_speed()
        } else {
            PHOTO_CHARGE_CRUISE_RATE * anm_game_speed()
        };
        self.charge += step;
        if self.charge > 1.0 {
            self.charge = 1.0;
        }
        self.charge_timer.tick();
    }

    pub fn draw(
        &self,
        bundle: &mut AnmManager,
        rec: &mut Recorder,
        task: &PhotoTask,
    ) {
        let suppressed = task.capture_active || task.gameplay_load_active;
        if !suppressed {
            for vm in &self.viewfinder_vms {
                let mut vm = vm.clone();
                bundle.draw_external_vm(&mut vm, rec);
            }
        }
        // Visibility sweep on the 9 tracking/corner VMs.
        for id in &self.vm_ids[..9] {
            if *id != 0 && let Some(vm) = bundle.get_vm_mut(*id) {
                if suppressed {
                    vm.flags &= !F_DRAW_ENABLED;
                } else {
                    vm.flags |= F_DRAW_ENABLED;
                }
            }
        }
    }

    pub fn sync_vm_positions(&self, bundle: &mut AnmManager) {
        let screen = photo_to_screen(self.viewfinder_position);
        bundle.set_position(self.vm_ids[0], screen);
        bundle.set_position(self.vm_ids[1], screen);
        bundle.set_position(self.vm_ids[9], screen);
        bundle.set_position(self.vm_ids[10], screen);
        for vm in &self.viewfinder_vms {
            let _ = vm;
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoPlayer {
    pub mode: i32,
    pub effect_anm: Option<LoadedId>,
    pub effect_vm: AnmVm,
    pub movement_state: i32,
    pub camera_tracking_mode: i32,
    pub previous_position: Float3,
    pub position_history: [Float3; PHOTO_PLAYER_POSITION_HISTORY_COUNT],
    pub hurtbox_bounds_min: Float3,
    pub hurtbox_bounds_max: Float3,
    pub graze_bounds_min: Float3,
    pub graze_bounds_max: Float3,
    pub hurtbox_half_size: Float3,
    pub graze_half_size: Float3,
    pub photo_target_half_size: Float3,
    pub velocity: Float3,
    pub current_horizontal_speed: f32,
    pub current_vertical_speed: f32,
    pub shot_file: Option<PhotoSht>,
    pub state_timer: Timer,
    pub completion_timer: Timer,
    pub focus_vm: u32,
    pub player_position: Float3,
    pub camera: PhotoCameraState,
    pub movement_scale: f32,
    pub photo_target_bounds_min: Float3,
    pub photo_target_bounds_max: Float3,
}

impl Default for PhotoPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoPlayer {
    pub fn new() -> Self {
        Self {
            mode: PHOTO_PLAYER_MODE_ENTERING,
            effect_anm: None,
            effect_vm: AnmVm::default(),
            movement_state: PHOTO_PLAYER_DIRECTION_NONE,
            camera_tracking_mode: PHOTO_PLAYER_CAMERA_TRACKING_FREE,
            previous_position: Float3::ZERO,
            position_history: [Float3::ZERO; PHOTO_PLAYER_POSITION_HISTORY_COUNT],
            hurtbox_bounds_min: Float3::ZERO,
            hurtbox_bounds_max: Float3::ZERO,
            graze_bounds_min: Float3::ZERO,
            graze_bounds_max: Float3::ZERO,
            hurtbox_half_size: Float3::ZERO,
            graze_half_size: Float3::ZERO,
            photo_target_half_size: Float3::ZERO,
            velocity: Float3::ZERO,
            current_horizontal_speed: 0.0,
            current_vertical_speed: 0.0,
            shot_file: None,
            state_timer: Timer::new(),
            completion_timer: Timer::new(),
            focus_vm: 0,
            player_position: Float3::ZERO,
            camera: PhotoCameraState::new(),
            movement_scale: 1.0,
            photo_target_bounds_min: Float3::ZERO,
            photo_target_bounds_max: Float3::ZERO,
        }
    }

    /// `PhotoPlayer::Initialize` (with `player.anm` slot 7 and `player.sht`).
    pub fn initialize(
        &mut self,
        bundle: &mut AnmManager,
        player_anm: LoadedId,
        photo_anm: LoadedId,
        bullet_anm: LoadedId,
        sht: PhotoSht,
    ) -> Result<(), String> {
        self.effect_anm = Some(player_anm);
        self.shot_file = Some(sht);
        self.camera.initialize(bundle, photo_anm, bullet_anm);
        self.effect_vm = AnmVm::default();
        self.effect_vm.initialize();
        bundle.initialize_vm_ref(&mut self.effect_vm, player_anm, PHOTO_PLAYER_SCRIPT_IDLE);
        self.player_position = Float3::new(0.0, PHOTO_PLAYER_START_Y, 0.0);
        self.state_timer = Timer::new();
        self.state_timer.set_current(-1);
        let Some(shot) = self.shot_file.as_ref() else {
            return Err("player shot data missing".to_owned());
        };
        let (hurtbox, graze, photo_target) =
            (shot.hurtbox_size / 2.0, shot.graze_size / 2.0, shot.photo_target_size / 2.0);
        self.hurtbox_half_size = Float3::new(
            hurtbox,
            hurtbox,
            PHOTO_PLAYER_BOUNDS_HALF_DEPTH,
        );
        self.graze_half_size = Float3::new(
            graze,
            graze,
            PHOTO_PLAYER_BOUNDS_HALF_DEPTH,
        );
        self.photo_target_half_size = Float3::new(
            photo_target,
            photo_target,
            PHOTO_PLAYER_BOUNDS_HALF_DEPTH,
        );
        self.mode = PHOTO_PLAYER_MODE_ENTERING;
        self.completion_timer.initialize();
        self.movement_scale = 1.0;
        Ok(())
    }

    pub fn angle_to_point(&self, point: Float3) -> f32 {
        let dx = point.x - self.player_position.x;
        let dy = point.y - self.player_position.y;
        if dy == 0.0 && dx == 0.0 {
            return fmath::PI / 2.0;
        }
        fmath::atan2_f(dy, dx)
    }

    pub fn angle_from_point(&self, position: Float3) -> f32 {
        let dx = self.player_position.x - position.x;
        let dy = self.player_position.y - position.y;
        if dy == 0.0 && dx == 0.0 {
            return fmath::PI / 2.0;
        }
        fmath::atan2_f(dy, dx)
    }

    pub fn update_main_state(&mut self, input: &InputBinding, bundle: &mut AnmManager, bullet_anm: LoadedId) {
        let cur = input.current;
        let mut horizontal_speed = 0.0f32;
        let mut y_speed = 0.0f32;
        if self.camera.mode != PHOTO_CAMERA_CHARGING {
            self.movement_state = if cur & UP_LEFT == UP_LEFT {
                PHOTO_PLAYER_DIRECTION_UP_LEFT
            } else if cur & DOWN_LEFT == DOWN_LEFT {
                PHOTO_PLAYER_DIRECTION_DOWN_LEFT
            } else if cur & UP_RIGHT == UP_RIGHT {
                PHOTO_PLAYER_DIRECTION_UP_RIGHT
            } else if cur & DOWN_RIGHT == DOWN_RIGHT {
                PHOTO_PLAYER_DIRECTION_DOWN_RIGHT
            } else if cur & DOWN != 0 {
                PHOTO_PLAYER_DIRECTION_DOWN
            } else if cur & UP != 0 {
                PHOTO_PLAYER_DIRECTION_UP
            } else if cur & LEFT != 0 {
                PHOTO_PLAYER_DIRECTION_LEFT
            } else if cur & RIGHT != 0 {
                PHOTO_PLAYER_DIRECTION_RIGHT
            } else {
                PHOTO_PLAYER_DIRECTION_NONE
            };
        } else {
            self.movement_state = PHOTO_PLAYER_DIRECTION_NONE;
        }
        self.camera_tracking_mode = if cur & AIM != 0 {
            PHOTO_PLAYER_CAMERA_TRACKING_TARGET
        } else {
            PHOTO_PLAYER_CAMERA_TRACKING_FREE
        };
        let Some(shot) = self.shot_file.as_ref() else {
            return;
        };
        if self.camera_tracking_mode != PHOTO_PLAYER_CAMERA_TRACKING_FREE {
            if self.focus_vm == 0 {
                self.focus_vm = bundle.create_vm_variant0(
                    bullet_anm,
                    BULLET_ANM_SCRIPT_PLAYER_AIM_EFFECT,
                    6,
                );
            }
            match self.movement_state {
                PHOTO_PLAYER_DIRECTION_RIGHT => horizontal_speed = shot.focused_axis_speed,
                PHOTO_PLAYER_DIRECTION_LEFT => horizontal_speed = -shot.focused_axis_speed,
                PHOTO_PLAYER_DIRECTION_UP => y_speed = -shot.focused_axis_speed,
                PHOTO_PLAYER_DIRECTION_DOWN => y_speed = shot.focused_axis_speed,
                PHOTO_PLAYER_DIRECTION_UP_LEFT => {
                    horizontal_speed = -shot.focused_diagonal_speed;
                    y_speed = horizontal_speed;
                }
                PHOTO_PLAYER_DIRECTION_DOWN_LEFT => {
                    y_speed = shot.focused_diagonal_speed;
                    horizontal_speed = -y_speed;
                }
                PHOTO_PLAYER_DIRECTION_UP_RIGHT => {
                    horizontal_speed = shot.focused_diagonal_speed;
                    y_speed = -horizontal_speed;
                }
                PHOTO_PLAYER_DIRECTION_DOWN_RIGHT => {
                    horizontal_speed = shot.focused_diagonal_speed;
                    y_speed = horizontal_speed;
                }
                _ => {}
            }
            if cur & PHOTO != 0 {
                y_speed *= PHOTO_PLAYER_AIMING_SPEED_RATE;
                horizontal_speed *= PHOTO_PLAYER_AIMING_SPEED_RATE;
                self.camera_tracking_mode = PHOTO_PLAYER_CAMERA_TRACKING_TARGET_SLOW;
            }
        } else {
            if self.focus_vm != 0 {
                bundle.set_pending_interrupt(self.focus_vm, 1);
                self.focus_vm = 0;
            }
            match self.movement_state {
                PHOTO_PLAYER_DIRECTION_RIGHT => horizontal_speed = shot.normal_axis_speed,
                PHOTO_PLAYER_DIRECTION_LEFT => horizontal_speed = -shot.normal_axis_speed,
                PHOTO_PLAYER_DIRECTION_UP => y_speed = -shot.normal_axis_speed,
                PHOTO_PLAYER_DIRECTION_DOWN => y_speed = shot.normal_axis_speed,
                PHOTO_PLAYER_DIRECTION_UP_LEFT => {
                    horizontal_speed = -shot.normal_diagonal_speed;
                    y_speed = horizontal_speed;
                }
                PHOTO_PLAYER_DIRECTION_DOWN_LEFT => {
                    y_speed = shot.normal_diagonal_speed;
                    horizontal_speed = -y_speed;
                }
                PHOTO_PLAYER_DIRECTION_UP_RIGHT => {
                    horizontal_speed = shot.normal_diagonal_speed;
                    y_speed = -horizontal_speed;
                }
                PHOTO_PLAYER_DIRECTION_DOWN_RIGHT => {
                    horizontal_speed = shot.normal_diagonal_speed;
                    y_speed = horizontal_speed;
                }
                _ => {}
            }
        }
        horizontal_speed *= self.movement_scale;
        y_speed *= self.movement_scale;
        let Some(player_anm) = self.effect_anm else {
            return;
        };
        if horizontal_speed < 0.0 && self.current_horizontal_speed >= 0.0 {
            bundle.start_loaded_script_ref(&mut self.effect_vm, player_anm, PHOTO_PLAYER_SCRIPT_MOVE_LEFT);
        } else if horizontal_speed == 0.0 && self.current_horizontal_speed < 0.0 {
            bundle.start_loaded_script_ref(&mut self.effect_vm, player_anm, PHOTO_PLAYER_SCRIPT_RETURN_FROM_LEFT);
        }
        if horizontal_speed > 0.0 && self.current_horizontal_speed <= 0.0 {
            bundle.start_loaded_script_ref(&mut self.effect_vm, player_anm, PHOTO_PLAYER_SCRIPT_MOVE_RIGHT);
        } else if horizontal_speed == 0.0 && self.current_horizontal_speed > 0.0 {
            bundle.start_loaded_script_ref(&mut self.effect_vm, player_anm, PHOTO_PLAYER_SCRIPT_RETURN_FROM_RIGHT);
        }

        self.current_horizontal_speed = horizontal_speed;
        self.current_vertical_speed = y_speed;
        self.velocity.x = horizontal_speed * anm_game_speed();
        self.velocity.y = y_speed * anm_game_speed();
        self.player_position.x += self.velocity.x;
        self.player_position.y += self.velocity.y;
        self.player_position.x = (self.player_position.x * PHOTO_PLAYER_POSITION_STEPS).floor()
            / PHOTO_PLAYER_POSITION_STEPS;
        self.player_position.y = (self.player_position.y * PHOTO_PLAYER_POSITION_STEPS).floor()
            / PHOTO_PLAYER_POSITION_STEPS;
        self.player_position.x = self.player_position.x.clamp(-PLAYFIELD_MOVE_LIMIT_X, PLAYFIELD_MOVE_LIMIT_X);
        self.player_position.y = self.player_position.y.clamp(PLAYFIELD_MOVE_LIMIT_TOP, PLAYFIELD_MOVE_LIMIT_BOTTOM);
        self.hurtbox_bounds_min = self.player_position.sub(self.hurtbox_half_size);
        self.hurtbox_bounds_max = self.player_position.add(self.hurtbox_half_size);
        self.graze_bounds_min = self.player_position.sub(self.graze_half_size);
        self.graze_bounds_max = self.player_position.add(self.graze_half_size);
        self.photo_target_bounds_min = self.player_position.sub(self.photo_target_half_size);
        self.photo_target_bounds_max = self.player_position.add(self.photo_target_half_size);

        if self.focus_vm != 0 {
            let screen = photo_to_screen(self.player_position);
            bundle.set_position(self.focus_vm, screen);
        }
        if y_speed != 0.0 || horizontal_speed != 0.0 {
            for i in (1..PHOTO_PLAYER_POSITION_HISTORY_COUNT).rev() {
                self.position_history[i] = self.position_history[i - 1];
            }
            self.position_history[0] = self.player_position;
        }
    }

    pub fn check_bullet_collision(
        &mut self,
        position: Float3,
        size: Float3,
        bundle: &mut AnmManager,
        bullet_anm: LoadedId,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) -> bool {
        let bounds_min = Float3::new(position.x - size.x / 2.0, position.y - size.y / 2.0, 0.0);
        let bounds_max = Float3::new(position.x + size.x / 2.0, position.y + size.y / 2.0, 0.0);
        if self.hurtbox_bounds_min.x > bounds_max.x
            || self.hurtbox_bounds_min.y > bounds_max.y
            || self.hurtbox_bounds_max.x < bounds_min.x
            || self.hurtbox_bounds_max.y < bounds_min.y
        {
            return false;
        }
        if self.mode == PHOTO_PLAYER_MODE_DEATH_TRANSITION
            || self.mode == PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION
        {
            return false;
        }
        self.die(bundle, bullet_anm, sound, task);
        true
    }

    pub fn die(
        &mut self,
        bundle: &mut AnmManager,
        bullet_anm: LoadedId,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) {
        self.mode = PHOTO_PLAYER_MODE_DEATH_TRANSITION;
        let screen = photo_to_screen(self.player_position);
        let id = bundle.create_vm_at_screen(
            bullet_anm,
            BULLET_ANM_SCRIPT_PLAYER_DEATH_EFFECT,
            screen,
            0,
        );
        let _ = id;
        for _ in 0..PHOTO_PLAYER_DEATH_PARTICLE_COUNT {
            let _ = bundle.create_vm_at_screen(
                bullet_anm,
                BULLET_ANM_SCRIPT_DEATH_PARTICLE,
                screen,
                0,
            );
        }
        self.completion_timer.initialize();
        if !task.photo_sound_suppressed {
            sound.queue_effect(0x04, 0); // SOUND_PICHUN
        }
        set_anm_game_speed(PHOTO_PLAYER_DEATH_GAME_SPEED);
    }

    pub fn calc_laser_hitbox(&mut self, origin: Float3, angle: f32, width: f32, length: f32) -> bool {
        let incoming_min = self.player_position.sub(origin);
        let mut incoming_max = Float3::ZERO;
        rotate(&mut incoming_max, incoming_min, -angle);
        let incoming_min = incoming_max.sub(self.hurtbox_half_size);
        let incoming_max = incoming_max.add(self.hurtbox_half_size);
        if incoming_min.x > length
            || width / 2.0 < incoming_min.y
            || incoming_max.x < 0.0
            || incoming_max.y < -width / 2.0
        {
            return false;
        }
        if self.mode == PHOTO_PLAYER_MODE_DEATH_TRANSITION
            || self.mode == PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION
        {
            return false;
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn hurt_by_laser(
        &mut self,
        origin: Float3,
        angle: f32,
        width: f32,
        length: f32,
        bundle: &mut AnmManager,
        bullet_anm: LoadedId,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) -> bool {
        if self.calc_laser_hitbox(origin, angle, width, length) {
            self.die(bundle, bullet_anm, sound, task);
            true
        } else {
            false
        }
    }

    /// Entering timer values helper: mode transition uses `completion_timer`.
    pub fn update_entering_y(&mut self) {
        self.player_position.y = -PHOTO_PLAYER_ENTRY_DISTANCE
            * self.completion_timer.current as f32
            / PHOTO_PLAYER_ENTRY_FRAMES as f32
            + PHOTO_PLAYER_ENTRY_START_Y;
    }

    pub fn draw_player(&mut self, bundle: &mut AnmManager, rec: &mut Recorder) {
        if self.mode == PHOTO_PLAYER_MODE_DEATH_TRANSITION {
            return;
        }
        self.effect_vm.position_offset = photo_to_screen(self.player_position);
        bundle.draw_external_vm(&mut self.effect_vm, rec);
    }
}

/// `Rotate` (RuntimeMath.cpp): rotates vector into output by angle (2D).
pub fn rotate(output: &mut Float3, input: Float3, angle: f32) {
    let c = fmath::cos_f(angle);
    let s = fmath::sin_f(angle);
    output.x = input.x * c - input.y * s;
    output.y = input.x * s + input.y * c;
    output.z = input.z;
}

/// Rotation matrix helper used by laser/particle geometry.
pub fn rotation_matrix(angle: f32) -> Matrix {
    Matrix::rotation_z(angle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angle_helpers_match_reference_conventions() {
        let mut p = PhotoPlayer::new();
        p.player_position = Float3::new(10.0, 20.0, 0.0);
        assert_eq!(p.angle_from_point(Float3::new(10.0, 20.0, 0.0)), fmath::PI / 2.0);
        assert!((p.angle_to_point(Float3::new(10.0, 30.0, 0.0)) - fmath::PI / 2.0).abs() < 1e-5);
        assert!(p.angle_to_point(Float3::new(20.0, 20.0, 0.0)).abs() < 1e-5);
    }
}
