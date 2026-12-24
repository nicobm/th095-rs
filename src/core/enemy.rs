//! `PhotoEnemyLayout.hpp`, `PhotoEnemyManagerLayout.hpp`, `EnemyMovement.cpp`,
//! `EnemyShotAnm.cpp`: compact TH095 boss/enemy state and manager storage.

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::bullet::{PhotoBulletSpawnDescriptor, PhotoBulletTransformRecord};
use crate::core::fmath;
use crate::core::sound::SoundQueue;
use crate::core::timer::{Timer, anm_game_speed};
use crate::core::types::{Float2, Float3};
use crate::formats::ecl::{EclInstructionHeader, PhotoEclFile};

pub const PHOTO_TARGET_SLOT_COUNT: usize = 8;
pub const PHOTO_ENEMY_POOL_CAPACITY: usize = 128;
pub const PHOTO_ENEMY_TIMELINE_COUNT: usize = 16;
pub const PHOTO_ENEMY_TIMELINE_SLOT_COUNT: usize = 4;
pub const PHOTO_ENEMY_DRAW_GROUP_COUNT: usize = 4;
pub const PHOTO_ENEMY_SCHEDULE_SLOT_COUNT: usize = 10;
pub const PHOTO_ENEMY_SCHEDULE_INACTIVE: i32 = -1;
pub const PHOTO_ENEMY_NO_ANM_SCRIPT: i16 = -1;
pub const PHOTO_ENEMY_NO_SUBROUTINE: i16 = -1;
pub const PHOTO_ENEMY_SUBROUTINE_TIMEOUT: usize = 30;
pub const PHOTO_ENEMY_SUBROUTINE_PHOTO_LIMIT: usize = 31;
pub const PHOTO_ENEMY_SUBROUTINE_SLOT_COUNT: usize = 32;
pub const PHOTO_ENEMY_DEFAULT_COLLISION_SIZE: f32 = 24.0;
pub const PHOTO_ENEMY_DEFAULT_SCORE: i32 = 100;
pub const PHOTO_ENEMY_ATTACHED_VM_FOLLOW_RATE: f32 = 0.07;
pub const PHOTO_ENEMY_PULSE_START_SCALE: f32 = 2.0;
pub const PHOTO_ENEMY_NO_ITEM_DROP: i32 = -1;
pub const PHOTO_ENEMY_ECL_TIMER_WORD_UNSET: i32 = -1;
pub const PHOTO_ENEMY_UPDATE_RUN_LOGIC: u8 = 0;
pub const PHOTO_ENEMY_UPDATE_ENQUEUE_ONLY: u8 = 1;
pub const PHOTO_ENEMY_UPDATE_TEARDOWN: u8 = 2;

pub const PHOTO_ENEMY_MOVEMENT_VELOCITY: u8 = 0;
pub const PHOTO_ENEMY_MOVEMENT_POLAR: u8 = 1;
pub const PHOTO_ENEMY_MOVEMENT_INTERPOLATED: u8 = 2;
pub const PHOTO_ENEMY_MOVEMENT_ORBIT: u8 = 3;

pub const ENEMY_ANM_DIRECTION_IDLE: u8 = 0;
pub const ENEMY_ANM_DIRECTION_LEFT: u8 = 1;
pub const ENEMY_ANM_DIRECTION_RIGHT: u8 = 2;
pub const ENEMY_ANM_DIRECTION_UNSET: u8 = 255;

pub const PHOTO_ENEMY_TURN_DEAD_ZONE: f32 = 0.01;

pub const ECL_SCRIPT_VARIABLE_COUNT: usize = 8;
pub const ENEMY_ECL_INTERPOLATION_SLOT_COUNT: usize = 8;
pub const ENEMY_ECL_CALL_STACK_DEPTH: usize = 16;
pub const ENEMY_ECL_CHILD_SLOT_COUNT: usize = 16;

// Bullet.anm effect scripts referenced by enemy runtime.
pub const BULLET_ANM_SCRIPT_ENEMY_DEATH_EFFECT: i32 = 0x123;
pub const BULLET_ANM_SCRIPT_DEATH_PARTICLE: i32 = 0x122;
pub const BULLET_ANM_SCRIPT_PHOTO_PULSE: i32 = 0x125;
pub const BULLET_ANM_SCRIPT_PHOTO_TARGET_MARKER: i32 = 0x127;
pub const BULLET_ANM_SCRIPT_PHOTO_CARD_TIMER: i32 = 0xd2;
pub const BULLET_ANM_SCRIPT_CHARGE_ITEM: i32 = 0x120;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EclCallParameters {
    pub ints: [i32; 4],
    pub floats: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EclScriptState {
    pub int_variables: [i32; ECL_SCRIPT_VARIABLE_COUNT],
    pub float_variables: [f32; ECL_SCRIPT_VARIABLE_COUNT],
    pub extra_int_variables: [i32; 4],
    pub extra_float_variables: [f32; 4],
    pub call_parameters: EclCallParameters,
}

impl Default for EclScriptState {
    fn default() -> Self {
        Self {
            int_variables: [0; ECL_SCRIPT_VARIABLE_COUNT],
            float_variables: [0.0; ECL_SCRIPT_VARIABLE_COUNT],
            extra_int_variables: [0; 4],
            extra_float_variables: [0.0; 4],
            call_parameters: EclCallParameters::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnemyEclInterpolationSlot {
    pub callback: bool,
    pub timer: Timer,
    pub duration: i32,
    pub callback_index: i32,
    pub easing: i32,
    pub parameters: [f32; 4],
    pub affected_variable: f32,
}

impl Default for EnemyEclInterpolationSlot {
    fn default() -> Self {
        Self {
            callback: false,
            timer: Timer::new(),
            duration: 0,
            callback_index: 0,
            easing: 0,
            parameters: [0.0; 4],
            affected_variable: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnemyEclContext {
    pub current_instr: Option<usize>,
    pub time: Timer,
    pub per_frame_callback: Option<u8>,
    pub per_frame_instruction: Option<usize>,
    pub script_state: EclScriptState,
    pub secondary_time: Timer,
    pub interpolation_slots: [EnemyEclInterpolationSlot; ENEMY_ECL_INTERPOLATION_SLOT_COUNT],
    pub child_context_slot: i32,
    pub sub_id: i16,
}

impl Default for EnemyEclContext {
    fn default() -> Self {
        Self {
            current_instr: None,
            time: Timer::new(),
            per_frame_callback: None,
            per_frame_instruction: None,
            script_state: EclScriptState::default(),
            secondary_time: Timer::new(),
            interpolation_slots: std::array::from_fn(|_| EnemyEclInterpolationSlot::default()),
            child_context_slot: 0,
            sub_id: 0,
        }
    }
}

impl EnemyEclContext {
    /// `PhotoEclManager::InitializeContext` (0x0040D?): restart a subroutine
    /// without clearing persistent script variables or interpolation slots.
    pub fn initialize_subroutine(&mut self, subroutine: i16, offset: Option<usize>) {
        if subroutine < 0 {
            return;
        }
        let Some(offset) = offset else {
            return;
        };
        self.current_instr = Some(offset);
        self.time = Timer::new();
        self.time.initialize();
        self.secondary_time = Timer::new();
        self.secondary_time.initialize();
        self.sub_id = subroutine;
    }
}

#[derive(Clone, Debug)]
pub struct EnemyChildEclBlock {
    pub sub_id: i32,
    pub call_stack_depth: i16,
    pub ecl_context: EnemyEclContext,
    pub call_stack: Vec<EnemyEclContext>,
}

impl Default for EnemyChildEclBlock {
    fn default() -> Self {
        Self {
            sub_id: 0,
            call_stack_depth: 0,
            ecl_context: EnemyEclContext::default(),
            call_stack: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhotoEnemyControl {
    pub active: bool,
    pub photo_target: bool,
    pub collidable: bool,
    pub unknown_003: bool,
    pub hidden_from_draw_groups: bool,
    pub excluded_from_photo_target_checks: bool,
    pub unknown_006: bool,
    pub unknown_007: bool,
    pub lifecycle_state: u8,
    pub movement_mode: u8,
    pub movement_easing: i32,
    pub defer_shot_instruction: bool,
    pub mirror_movement_x: bool,
    pub clamp_to_movement_bounds: bool,
    pub unknown_018: u8,
    pub unknown_021: bool,
    pub has_entered_playfield: bool,
    pub unknown_023: u8,
    pub suppress_ecl_call_stack: bool,
    pub unknown_025: bool,
    pub skip_offscreen_check: bool,
    pub unknown_027: bool,
    pub unknown_028: u8,
    pub unknown_029: u8,
    pub alternate_anm_bank: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhotoEnemySecondaryControl {
    pub unknown_000: u8,
    pub unknown_001: u8,
    pub unknown_002: u8,
    pub unknown_003: bool,
    pub unknown_004: bool,
    pub unknown_005: i32,
    pub show_photo_marker: bool,
    pub freeze_attached_vm: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnemyAnmScripts {
    pub idle_initial: i16,
    pub idle_from_left: i16,
    pub idle_from_right: i16,
    pub move_left: i16,
    pub move_right: i16,
    pub special: i16,
}

impl Default for EnemyAnmScripts {
    fn default() -> Self {
        Self {
            idle_initial: PHOTO_ENEMY_NO_ANM_SCRIPT,
            idle_from_left: PHOTO_ENEMY_NO_ANM_SCRIPT,
            idle_from_right: PHOTO_ENEMY_NO_ANM_SCRIPT,
            move_left: PHOTO_ENEMY_NO_ANM_SCRIPT,
            move_right: PHOTO_ENEMY_NO_ANM_SCRIPT,
            special: PHOTO_ENEMY_NO_ANM_SCRIPT,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnemyMovementBounds {
    pub lower: Float2,
    pub upper: Float2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhotoEnemyEclSchedule {
    pub photo_indices: [i32; PHOTO_ENEMY_SCHEDULE_SLOT_COUNT],
    pub subroutine_words: [i32; PHOTO_ENEMY_SCHEDULE_SLOT_COUNT],
}

impl Default for PhotoEnemyEclSchedule {
    fn default() -> Self {
        Self {
            photo_indices: [PHOTO_ENEMY_SCHEDULE_INACTIVE; PHOTO_ENEMY_SCHEDULE_SLOT_COUNT],
            subroutine_words: [0; PHOTO_ENEMY_SCHEDULE_SLOT_COUNT],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhotoEnemyEclTimerResetWords {
    pub first: i32,
    pub second: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EclShotInstruction {
    pub header: Option<EclInstructionHeader>,
    pub bullet_type: i16,
    pub color: i16,
    pub count1: i32,
    pub count2: i32,
    pub speed1: f32,
    pub speed2: f32,
    pub angle: f32,
    pub angle_step: f32,
    pub transform_flags: Option<u32>,
    pub header_opcode: i16,
    pub operand_flags: u16,
}

impl EclShotInstruction {
    pub fn parse(ecl: &PhotoEclFile, offset: usize) -> Option<Self> {
        let header = ecl.instruction_at(offset)?;
        let raw = &ecl.raw;
        let base = offset + 0x0c;
        let get_i16 = |o: usize| -> i16 {
            i16::from_le_bytes([*raw.get(o).unwrap_or(&0), *raw.get(o + 1).unwrap_or(&0)])
        };
        let get_i32 = |o: usize| -> i32 {
            i32::from_le_bytes([
                *raw.get(o).unwrap_or(&0),
                *raw.get(o + 1).unwrap_or(&0),
                *raw.get(o + 2).unwrap_or(&0),
                *raw.get(o + 3).unwrap_or(&0),
            ])
        };
        let get_f32 = |o: usize| f32::from_bits(get_i32(o) as u32);
        Some(Self {
            header: Some(header),
            bullet_type: get_i16(base),
            color: get_i16(base + 2),
            count1: get_i32(base + 4),
            count2: get_i32(base + 8),
            speed1: get_f32(base + 12),
            speed2: get_f32(base + 16),
            angle: get_f32(base + 20),
            angle_step: get_f32(base + 24),
            transform_flags: Some(get_i32(base + 0x1c) as u32),
            header_opcode: header.opcode,
            operand_flags: header.operand_flags,
        })
    }
}

#[derive(Clone, Debug)]
pub struct PhotoEnemy {
    pub vm: AnmVm,
    pub anm_handles: [u32; 2],
    pub main_ecl_context: EnemyEclContext,
    pub call_stack: Vec<EnemyEclContext>,
    pub ecl_int_variables: [i32; ECL_SCRIPT_VARIABLE_COUNT],
    pub ecl_float_variables: [f32; ECL_SCRIPT_VARIABLE_COUNT],
    pub main_ecl_call_stack_depth: i16,
    pub active_ecl_call_stack_depth: i16,
    pub photo_capture_ecl_subroutine_id: i16,
    pub ecl_subroutine_ids: [i16; PHOTO_ENEMY_SUBROUTINE_SLOT_COUNT],
    pub pending_ecl_subroutine_index: i16,
    pub position: Float3,
    pub position_offset: Float3,
    pub velocity: Float3,
    pub previous_position: Float3,
    pub position_delta: Float3,
    pub collision_size: Float3,
    pub secondary_hitbox_dimensions: Float3,
    pub world_position: Float3,
    pub movement_angle: f32,
    pub angular_velocity: f32,
    pub orbit_angle: f32,
    pub orbit_angular_velocity: f32,
    pub speed: f32,
    pub acceleration: f32,
    pub orbit_radius: f32,
    pub radial_velocity: f32,
    pub shoot_offset: Float3,
    pub movement_interpolation_delta: Float3,
    pub movement_interpolation_origin: Float3,
    pub movement_timer: Timer,
    pub movement_duration: i32,
    pub life: i32,
    pub maximum_life: i32,
    pub phase_starting_life: i32,
    pub score: i32,
    pub enemy_index: i32,
    pub ecl_timer: Timer,
    pub state_timer: Timer,
    pub display_color: u32,
    pub bullet_spawn_descriptor: PhotoBulletSpawnDescriptor,
    pub pending_shot_instruction: EclShotInstruction,
    pub shoot_interval_frames: i32,
    pub shoot_interval_timer: Timer,
    pub item_drop_type: i32,
    pub timeline_param0: i32,
    pub timeline_param1: i32,
    pub photo_target_slot: u8,
    pub unknown_2be6: [u8; 2],
    pub auxiliary_timer: Timer,
    pub control: PhotoEnemyControl,
    pub secondary_control: PhotoEnemySecondaryControl,
    pub photo_marker_pulse_timer: Timer,
    pub anm_direction: u8,
    pub draw_group: u8,
    pub anm_scripts: EnemyAnmScripts,
    pub photo_pulse_vm_id: u32,
    pub photo_marker_vm_id: u32,
    pub photo_pulse_timer: Timer,
    pub photo_pulse_duration_timer: Timer,
    pub movement_bounds: EnemyMovementBounds,
    pub minimum_player_distance_squared: f32,
    pub unknown_2c50: i32,
    pub ecl_schedule: PhotoEnemyEclSchedule,
    pub ecl_timer_reset_words: PhotoEnemyEclTimerResetWords,
    pub child_ecl_blocks: Vec<Option<EnemyChildEclBlock>>,
    pub timer_4cac: Timer,
    pub attached_vm_id: u32,
}

impl Default for PhotoEnemy {
    fn default() -> Self {
        let mut spawn = PhotoBulletSpawnDescriptor::default();
        spawn.spawn_sound = 0x07;
        spawn.transform_sound = 0x18;
        let control = PhotoEnemyControl {
            active: true,
            collidable: false,
            unknown_003: true,
            unknown_006: true,
            skip_offscreen_check: true,
            ..Default::default()
        };
        let secondary = PhotoEnemySecondaryControl::default();
        Self {
            vm: AnmVm::default(),
            anm_handles: [0; 2],
            main_ecl_context: EnemyEclContext::default(),
            call_stack: Vec::new(),
            ecl_int_variables: [0; ECL_SCRIPT_VARIABLE_COUNT],
            ecl_float_variables: [0.0; ECL_SCRIPT_VARIABLE_COUNT],
            main_ecl_call_stack_depth: 0,
            active_ecl_call_stack_depth: 0,
            photo_capture_ecl_subroutine_id: PHOTO_ENEMY_NO_SUBROUTINE,
            ecl_subroutine_ids: [0; PHOTO_ENEMY_SUBROUTINE_SLOT_COUNT],
            pending_ecl_subroutine_index: PHOTO_ENEMY_NO_SUBROUTINE,
            position: Float3::ZERO,
            position_offset: Float3::ZERO,
            velocity: Float3::ZERO,
            previous_position: Float3::ZERO,
            position_delta: Float3::ZERO,
            collision_size: Float3::new(
                PHOTO_ENEMY_DEFAULT_COLLISION_SIZE,
                PHOTO_ENEMY_DEFAULT_COLLISION_SIZE,
                PHOTO_ENEMY_DEFAULT_COLLISION_SIZE,
            ),
            secondary_hitbox_dimensions: Float3::ZERO,
            world_position: Float3::ZERO,
            movement_angle: 0.0,
            angular_velocity: 0.0,
            orbit_angle: 0.0,
            orbit_angular_velocity: 0.0,
            speed: 0.0,
            acceleration: 0.0,
            orbit_radius: 0.0,
            radial_velocity: 0.0,
            shoot_offset: Float3::ZERO,
            movement_interpolation_delta: Float3::ZERO,
            movement_interpolation_origin: Float3::ZERO,
            movement_timer: Timer::new(),
            movement_duration: 0,
            life: 1,
            maximum_life: 0,
            phase_starting_life: 0,
            score: PHOTO_ENEMY_DEFAULT_SCORE,
            enemy_index: -1,
            ecl_timer: Timer::new(),
            state_timer: Timer::new(),
            display_color: 0xffff_ffff,
            bullet_spawn_descriptor: spawn,
            pending_shot_instruction: EclShotInstruction::default(),
            shoot_interval_frames: 0,
            shoot_interval_timer: Timer::new(),
            item_drop_type: 0,
            timeline_param0: 0,
            timeline_param1: 0,
            photo_target_slot: 0,
            unknown_2be6: [0; 2],
            auxiliary_timer: Timer::new(),
            control,
            secondary_control: secondary,
            photo_marker_pulse_timer: Timer::new(),
            anm_direction: ENEMY_ANM_DIRECTION_UNSET,
            draw_group: 0,
            anm_scripts: EnemyAnmScripts::default(),
            photo_pulse_vm_id: 0,
            photo_marker_vm_id: 0,
            photo_pulse_timer: Timer::new(),
            photo_pulse_duration_timer: Timer::new(),
            movement_bounds: EnemyMovementBounds::default(),
            minimum_player_distance_squared: 0.0,
            unknown_2c50: 0,
            ecl_schedule: PhotoEnemyEclSchedule::default(),
            ecl_timer_reset_words: PhotoEnemyEclTimerResetWords {
                first: PHOTO_ENEMY_ECL_TIMER_WORD_RESET_UNSET,
                second: PHOTO_ENEMY_ECL_TIMER_WORD_RESET_UNSET,
            },
            child_ecl_blocks: vec![None; ENEMY_ECL_CHILD_SLOT_COUNT],
            timer_4cac: Timer::new(),
            attached_vm_id: 0,
        }
    }
}

const PHOTO_ENEMY_ECL_TIMER_WORD_RESET_UNSET: i32 = PHOTO_ENEMY_ECL_TIMER_WORD_UNSET;

impl PhotoEnemy {
    pub fn has_active_photo_pulse(&self) -> bool {
        self.photo_pulse_timer.current > 0
    }

    pub fn integrate_movement(&mut self) {
        self.position_delta = self.position.sub(self.previous_position);
        self.previous_position = self.position;
        let speed = anm_game_speed();
        if !self.control.mirror_movement_x {
            self.position.x += speed * self.velocity.x;
        } else {
            self.position.x -= speed * self.velocity.x;
        }
        self.position.y += speed * self.velocity.y;
        self.position.z += speed * self.velocity.z;
    }

    pub fn clamp_position(&mut self) {
        if self.control.clamp_to_movement_bounds {
            self.position.x = self
                .position
                .x
                .clamp(self.movement_bounds.lower.x, self.movement_bounds.upper.x);
            self.position.y = self
                .position
                .y
                .clamp(self.movement_bounds.lower.y, self.movement_bounds.upper.y);
        }
    }

    pub fn update_movement(&mut self) {
        let frame_rate = anm_game_speed();
        match self.control.movement_mode {
            PHOTO_ENEMY_MOVEMENT_ORBIT => {
                self.orbit_angle = fmath::add_normalize_angle(
                    self.orbit_angle,
                    frame_rate * self.orbit_angular_velocity,
                );
                self.orbit_radius = frame_rate * self.radial_velocity + self.orbit_radius;
                let mut polar_velocity = Float3::ZERO;
                polar_velocity.from_angle_magnitude(self.orbit_angle, self.orbit_radius);
                self.velocity = Float3::new(
                    polar_velocity.x + self.movement_interpolation_origin.x - self.position.x,
                    polar_velocity.y + self.movement_interpolation_origin.y - self.position.y,
                    polar_velocity.z + self.movement_interpolation_origin.z - self.position.z,
                );
                self.movement_angle = fmath::atan2_f(self.velocity.y, self.velocity.x);
                if self.movement_duration > 0 {
                    self.movement_timer.decrement(1);
                    if self.movement_timer.current <= 0 {
                        self.control.movement_mode = PHOTO_ENEMY_MOVEMENT_VELOCITY;
                    }
                }
            }
            PHOTO_ENEMY_MOVEMENT_POLAR => {
                self.movement_angle = fmath::add_normalize_angle(
                    self.movement_angle,
                    frame_rate * self.angular_velocity,
                );
                self.speed = frame_rate * self.acceleration + self.speed;
                self.velocity.from_angle_magnitude(self.movement_angle, self.speed);
                self.velocity.z = 0.0;
                if self.movement_duration > 0 {
                    self.movement_timer.decrement(1);
                    if self.movement_timer.current <= 0 {
                        self.control.movement_mode = PHOTO_ENEMY_MOVEMENT_VELOCITY;
                    }
                }
            }
            PHOTO_ENEMY_MOVEMENT_INTERPOLATED => {
                self.movement_timer.decrement(1);
                let mut progress = 1.0
                    - self.movement_timer.current as f32 / self.movement_duration.max(1) as f32;
                if progress < 0.0 {
                    progress = 0.0;
                }
                match self.control.movement_easing {
                    1 => progress *= progress,
                    2 => progress = progress * progress * progress,
                    3 => progress = progress * progress * progress * progress,
                    4 => {
                        progress = 1.0 - progress;
                        progress *= progress;
                        progress = 1.0 - progress;
                    }
                    5 => {
                        progress = 1.0 - progress;
                        progress = progress * progress * progress;
                        progress = 1.0 - progress;
                    }
                    6 => {
                        progress = 1.0 - progress;
                        progress = progress * progress * progress * progress;
                        progress = 1.0 - progress;
                    }
                    _ => {}
                }
                let new_pos = self
                    .movement_interpolation_origin
                    .add(self.movement_interpolation_delta.scale(progress));
                self.velocity = new_pos.sub(self.position);
                if self.control.mirror_movement_x {
                    self.velocity.x = -self.velocity.x;
                }
                self.movement_angle = fmath::atan2_f(self.velocity.y, self.velocity.x);
                if self.movement_timer.current <= 0 {
                    self.control.movement_mode = PHOTO_ENEMY_MOVEMENT_VELOCITY;
                    self.position = self.movement_interpolation_origin.add(self.movement_interpolation_delta);
                    self.velocity = Float3::ZERO;
                }
            }
            _ => {}
        }
    }

    pub fn update_photo_marker_pulse(&mut self) {
        if self.secondary_control.show_photo_marker {
            self.photo_marker_pulse_timer.decrement(1);
            if self.photo_marker_pulse_timer.current <= 0 {
                self.secondary_control.show_photo_marker = false;
            }
        }
    }

    pub fn update_shot_and_anm(
        &mut self,
        anm: &mut AnmManager,
        enemy_anm: Option<LoadedId>,
        alternate_anm: Option<LoadedId>,
        sound: &mut SoundQueue,
    ) {
        // Shot cadence dispatch is handled by the world's ECL runtime to keep
        // operand resolution and bullet pool access together.
        if self.life <= 0 {
            return;
        }
        if self.anm_scripts.move_left >= 0 {
            let mut direction = ENEMY_ANM_DIRECTION_IDLE;
            if !self.control.mirror_movement_x {
                if self.velocity.x < -PHOTO_ENEMY_TURN_DEAD_ZONE {
                    direction = ENEMY_ANM_DIRECTION_LEFT;
                } else if self.velocity.x > PHOTO_ENEMY_TURN_DEAD_ZONE {
                    direction = ENEMY_ANM_DIRECTION_RIGHT;
                }
            } else if self.velocity.x < -PHOTO_ENEMY_TURN_DEAD_ZONE {
                direction = ENEMY_ANM_DIRECTION_RIGHT;
            } else if self.velocity.x > PHOTO_ENEMY_TURN_DEAD_ZONE {
                direction = ENEMY_ANM_DIRECTION_LEFT;
            }
            if self.anm_direction != direction {
                let loaded = if self.control.alternate_anm_bank {
                    alternate_anm
                } else {
                    enemy_anm
                };
                if let Some(loaded) = loaded {
                    let script = match direction {
                        ENEMY_ANM_DIRECTION_IDLE => {
                            if self.anm_direction == ENEMY_ANM_DIRECTION_UNSET {
                                self.anm_scripts.idle_initial
                            } else if self.anm_direction == ENEMY_ANM_DIRECTION_LEFT {
                                self.anm_scripts.idle_from_left
                            } else {
                                self.anm_scripts.idle_from_right
                            }
                        }
                        ENEMY_ANM_DIRECTION_LEFT => self.anm_scripts.move_left,
                        _ => self.anm_scripts.move_right,
                    };
                    anm.start_loaded_script_ref(&mut self.vm, loaded, script as i32);
                }
                self.anm_direction = direction;
            }
        }
        let _ = sound;
    }
}

#[derive(Clone, Debug)]
pub struct PhotoEnemyTimeline {
    pub timer: Timer,
    pub instruction_offset: Option<usize>,
}

impl Default for PhotoEnemyTimeline {
    fn default() -> Self {
        Self {
            timer: Timer::new(),
            instruction_offset: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoEnemyManager {
    pub spawn_template: PhotoEnemy,
    pub timelines: Vec<PhotoEnemyTimeline>,
    pub draw_groups: Vec<Vec<usize>>,
    pub photo_targets: [Option<usize>; PHOTO_TARGET_SLOT_COUNT],
    pub timeline_enemy_slots: [Option<usize>; PHOTO_ENEMY_TIMELINE_SLOT_COUNT],
    pub enemy_anm: Option<LoadedId>,
    pub alternate_enemy_anm: Option<LoadedId>,
    pub ecl_file: Option<PhotoEclFile>,
    pub enemy_pool: Vec<PhotoEnemy>,
    pub call_parameters: EclCallParameters,
    pub active_enemy_count: i32,
}

impl Default for PhotoEnemyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoEnemyManager {
    pub fn new() -> Self {
        let mut pool = vec![PhotoEnemy::default(); PHOTO_ENEMY_POOL_CAPACITY];
        for enemy in &mut pool {
            enemy.control.active = false;
        }
        Self {
            spawn_template: PhotoEnemy::default(),
            timelines: vec![PhotoEnemyTimeline::default(); PHOTO_ENEMY_TIMELINE_COUNT],
            draw_groups: vec![Vec::new(); PHOTO_ENEMY_DRAW_GROUP_COUNT],
            photo_targets: [None; PHOTO_TARGET_SLOT_COUNT],
            timeline_enemy_slots: [None; PHOTO_ENEMY_TIMELINE_SLOT_COUNT],
            enemy_anm: None,
            alternate_enemy_anm: None,
            ecl_file: None,
            enemy_pool: pool,
            call_parameters: EclCallParameters::default(),
            active_enemy_count: 0,
        }
    }

    pub fn initialize_timeline_slots(&mut self) {
        for t in &mut self.timelines {
            t.instruction_offset = None;
        }
    }

    pub fn deactivate(&mut self, enemy_index: usize) {
        if self.photo_targets.contains(&Some(enemy_index)) {
            // slot is cleared by scanning below
        }
        for slot in &mut self.photo_targets {
            if *slot == Some(enemy_index) {
                *slot = None;
            }
        }
        self.enemy_pool[enemy_index] = PhotoEnemy::default();
        self.enemy_pool[enemy_index].control.active = false;
    }

    pub fn spawn_enemy_slot(&mut self) -> Option<usize> {
        for (idx, enemy) in self.enemy_pool.iter().enumerate() {
            if !enemy.control.active {
                self.enemy_pool[idx] = self.spawn_template.clone();
                self.enemy_pool[idx].enemy_index = idx as i32;
                return Some(idx);
            }
        }
        None
    }

    pub fn reset_non_photo_targets(&mut self) {
        for idx in 0..self.enemy_pool.len() {
            if self.enemy_pool[idx].control.active && !self.enemy_pool[idx].control.photo_target {
                self.deactivate(idx);
            }
        }
    }

    pub fn restart_photo_target_ecls(&mut self, ecl_file: &PhotoEclFile) {
        for idx in self.photo_targets.iter().flatten().copied() {
            {
                let enemy = &mut self.enemy_pool[idx];
                let sub = enemy.ecl_subroutine_ids[PHOTO_ENEMY_SUBROUTINE_TIMEOUT];
                let off = ecl_file.subroutine_offset(sub);
                enemy.main_ecl_context.initialize_subroutine(sub, off);
            }
        }
    }

    pub fn reset_non_photo_targets_and_photo_target_ecls(&mut self, ecl_file: &PhotoEclFile) {
        self.reset_non_photo_targets();
        for idx in self.photo_targets.iter().flatten().copied() {
            {
                let enemy = &mut self.enemy_pool[idx];
                let sub = enemy.ecl_subroutine_ids[PHOTO_ENEMY_SUBROUTINE_PHOTO_LIMIT];
                let off = ecl_file.subroutine_offset(sub);
                enemy.main_ecl_context.initialize_subroutine(sub, off);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// `PhotoEnemyManager::CountPhotoTargets` (0x4168D0): find regular
    /// non-boss enemies inside the viewfinder, start or defer their capture
    /// ECL and queue the five charge items dropped at each position.
    pub fn count_photo_targets(
        &mut self,
        position: Float3,
        size: Float3,
        item_spawns: &mut Vec<(Float3, u32)>,
    ) -> i32 {
        let half = size.scale(0.5);
        let capture_min = position.sub(half);
        let capture_max = position.add(half);
        let mut count = 0;
        let ecl_file = self.ecl_file.as_ref();
        for enemy in &mut self.enemy_pool {
            if !enemy.control.active
                || enemy.control.photo_target
                || enemy.control.lifecycle_state != PHOTO_ENEMY_UPDATE_RUN_LOGIC
                || enemy.control.hidden_from_draw_groups
                || enemy.control.excluded_from_photo_target_checks
                || enemy.secondary_control.show_photo_marker
            {
                continue;
            }
            let enemy_min = enemy.position.sub(enemy.collision_size.scale(0.5));
            let enemy_max = enemy.position.add(enemy.collision_size.scale(0.5));
            if enemy_max.x < capture_min.x
                || enemy_min.x > capture_max.x
                || enemy_max.y < capture_min.y
                || enemy_min.y > capture_max.y
            {
                continue;
            }
            let sub = enemy.photo_capture_ecl_subroutine_id;
            if sub < 0 {
                enemy.control.lifecycle_state = PHOTO_ENEMY_UPDATE_ENQUEUE_ONLY;
            } else {
                let offset = ecl_file.and_then(|f| f.subroutine_offset(sub));
                enemy.main_ecl_context.initialize_subroutine(sub, offset);
            }
            item_spawns.push((enemy.position, 0xffff_ffff));
            item_spawns.push((enemy.position, 0xffff_0000));
            item_spawns.push((enemy.position, 0xff00_ff00));
            item_spawns.push((enemy.position, 0xff00_00ff));
            item_spawns.push((enemy.position, 0xff00_ffff));
            count += 1;
        }
        count
    }

    pub fn draw(&self, anm: &mut AnmManager, rec: &mut crate::out::drawlist::Recorder) {
        for group in &self.draw_groups {
            for &idx in group {
                let Some(enemy) = self.enemy_pool.get(idx) else { continue };
                let mut vm = enemy.vm.clone();
                vm.position_offset = crate::core::player::photo_to_screen(enemy.position);
                anm.draw_external_vm(&mut vm, rec);
            }
        }
    }
}

/// Pure movement helper for polar/vector motion used by ECL opcodes 65/66/74.
pub fn configure_polar_motion(
    enemy: &mut PhotoEnemy,
    duration: i32,
    easing: i32,
    angle: f32,
    speed: f32,
) {
    let angle = fmath::add_normalize_angle(angle, 0.0);
    let delta = Float3::new(
        fmath::cos_f(angle) * speed * duration as f32,
        fmath::sin_f(angle) * speed * duration as f32,
        0.0,
    );
    enemy.movement_interpolation_delta = delta;
    enemy.movement_interpolation_origin = enemy.world_position;
    enemy.movement_timer = Timer::new();
    enemy.movement_timer.set_current(duration);
    enemy.movement_duration = duration;
    enemy.control.movement_easing = easing;
    enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
    if enemy.control.mirror_movement_x {
        enemy.movement_interpolation_delta.x = -enemy.movement_interpolation_delta.x;
    }
}

pub fn configure_relative_motion(
    enemy: &mut PhotoEnemy,
    duration: i32,
    easing: i32,
    target_x: f32,
    target_y: f32,
) {
    let target = Float3::new(target_x, target_y, 0.0);
    enemy.movement_interpolation_delta = target.sub(enemy.world_position);
    enemy.movement_interpolation_origin = enemy.position;
    enemy.movement_timer = Timer::new();
    enemy.movement_timer.set_current(duration);
    enemy.movement_duration = duration;
    enemy.control.movement_easing = easing;
    enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
    enemy.velocity = Float3::ZERO;
    if enemy.control.mirror_movement_x {
        enemy.movement_interpolation_delta.x = -enemy.movement_interpolation_delta.x;
    }
}

/// Converts ECL rotating-laser / bullet shoot operand types. Used for tests.
pub fn transform_record(
    kind: u32,
    allow_while_active: i32,
    f0: f32,
    f1: f32,
    i2: i32,
    i3: i32,
) -> PhotoBulletTransformRecord {
    PhotoBulletTransformRecord {
        payload: crate::core::bullet::TransformPayload::from_f32_f32_i32_i32(f0, f1, i2, i3),
        kind,
        allow_while_active,
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_photo_targets_starts_capture_and_drops_color_items() {
        let mut mgr = PhotoEnemyManager::new();
        assert!(mgr.enemy_pool.iter().all(|e| !e.control.active));
        {
            let enemy = &mut mgr.enemy_pool[0];
            enemy.control.active = true;
            enemy.control.photo_target = false;
            enemy.control.lifecycle_state = PHOTO_ENEMY_UPDATE_RUN_LOGIC;
            enemy.position = Float3::new(20.0, 30.0, 0.0);
            enemy.collision_size = Float3::new(24.0, 24.0, 24.0);
            enemy.photo_capture_ecl_subroutine_id = -1;
        }
        // A boss photo target and an out-of-frame enemy are not captured here.
        {
            let target = &mut mgr.enemy_pool[1];
            target.control.active = true;
            target.control.photo_target = true;
            target.position = Float3::new(20.0, 30.0, 0.0);
        }
        {
            let far = &mut mgr.enemy_pool[2];
            far.control.active = true;
            far.position = Float3::new(200.0, 300.0, 0.0);
        }
        let mut spawns = Vec::new();
        let count = mgr.count_photo_targets(
            Float3::new(20.0, 30.0, 0.0),
            Float3::new(64.0, 64.0, 0.0),
            &mut spawns,
        );
        assert_eq!(count, 1);
        assert_eq!(
            mgr.enemy_pool[0].control.lifecycle_state,
            PHOTO_ENEMY_UPDATE_ENQUEUE_ONLY
        );
        assert_eq!(
            mgr.enemy_pool[1].control.lifecycle_state,
            PHOTO_ENEMY_UPDATE_RUN_LOGIC
        );
        assert_eq!(spawns.len(), 5);
        let colors: Vec<u32> = spawns.iter().map(|(_, c)| *c).collect();
        assert_eq!(
            colors,
            vec![0xffff_ffff, 0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0xff00_ffff]
        );
        assert!(spawns.iter().all(|(p, _)| *p == Float3::new(20.0, 30.0, 0.0)));
    }

    #[test]
    fn initialize_subroutine_preserves_script_state() {
        let mut ctx = EnemyEclContext::default();
        ctx.script_state.int_variables[0] = 42;
        ctx.script_state.extra_float_variables[1] = 3.5;
        ctx.per_frame_callback = Some(7);
        ctx.child_context_slot = 3;
        ctx.initialize_subroutine(5, Some(0x120));
        assert_eq!(ctx.current_instr, Some(0x120));
        assert_eq!(ctx.sub_id, 5);
        assert_eq!(ctx.time.current, 0);
        assert_eq!(ctx.time.previous, -999_999);
        assert_eq!(ctx.script_state.int_variables[0], 42);
        assert_eq!(ctx.script_state.extra_float_variables[1], 3.5);
        assert_eq!(ctx.per_frame_callback, Some(7));
        assert_eq!(ctx.child_context_slot, 3);
        // Negative subroutine ids are ignored just like InitializeContext.
        ctx.initialize_subroutine(-1, Some(0x200));
        assert_eq!(ctx.current_instr, Some(0x120));
        assert_eq!(ctx.sub_id, 5);
    }
}
