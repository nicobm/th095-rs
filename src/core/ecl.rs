//! TH095 ECL interpreter (`ecl/EclRun*.inl`, `EclOperands*.cpp`,
//! `EclHelpers.cpp`, `EclDependencies.cpp`, `EclExtended.cpp`).

use std::collections::BTreeMap;

use crate::core::anm::{F_DRAW_ENABLED, F_FLIP_X, F_FLIP_Y};
use crate::core::bullet::{
    PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE, PHOTO_BULLET_KEEP_SPEED, PHOTO_BULLET_SCRIPT_BASES,
    PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND, PHOTO_BULLET_WIDTH_LARGE,
};
use crate::core::effect::{
    BULLET_ANM_SCRIPT_LASER_TAIL_BASE, PHOTO_LASER_DEFAULT_SPEED, PhotoRotatingLaserSpawnArgs,
    PhotoStraightLaserSpawnArgs,
};
use crate::core::enemy::{
    ENEMY_ANM_DIRECTION_IDLE, ENEMY_ANM_DIRECTION_LEFT, ENEMY_ANM_DIRECTION_RIGHT,
    ENEMY_ANM_DIRECTION_UNSET, ENEMY_ECL_CHILD_SLOT_COUNT, ENEMY_ECL_CALL_STACK_DEPTH,
    ENEMY_ECL_INTERPOLATION_SLOT_COUNT, EnemyChildEclBlock, EnemyEclContext, EclShotInstruction,
    PHOTO_ENEMY_MOVEMENT_INTERPOLATED, PHOTO_ENEMY_MOVEMENT_ORBIT, PHOTO_ENEMY_MOVEMENT_POLAR,
    PHOTO_ENEMY_NO_SUBROUTINE, PHOTO_ENEMY_TURN_DEAD_ZONE, PhotoEnemy,
};
use crate::core::fmath;
use crate::core::player::{
    PHOTO_CAMERA_CHARGING, PLAYFIELD_SCREEN_LEFT, PLAYFIELD_SCREEN_TOP, photo_to_screen,
};
use crate::core::screen_effect::{ScreenEffect, ScreenEffectType};
use crate::core::timer::{Timer, set_anm_game_speed};
use crate::core::types::Float3;
use crate::core::world::PhotoWorld;
use crate::formats::ecl::EclInstructionHeader;

const ECL_OPCODE_TERMINATE: i16 = 1;
// Context / arithmetic / flow opcodes.
const ECL_OPCODE_SET_SECONDARY_TIME: i16 = 2;
const ECL_OPCODE_NOP: i16 = 3;
const ECL_OPCODE_JUMP: i16 = 4;
const ECL_OPCODE_DECREMENT_AND_JUMP_IF_POSITIVE: i16 = 5;
const ECL_OPCODE_SET_INT: i16 = 6;
const ECL_OPCODE_SET_FLOAT: i16 = 7;
const ECL_OPCODE_SET_INT_RANDOM_SIGN: i16 = 8;
const ECL_OPCODE_SET_FLOAT_RANDOM_SIGN: i16 = 9;
const ECL_OPCODE_INT_ADD_ASSIGN: i16 = 10;
const ECL_OPCODE_INT_SUBTRACT_ASSIGN: i16 = 11;
const ECL_OPCODE_INT_MULTIPLY_ASSIGN: i16 = 12;
const ECL_OPCODE_INT_DIVIDE_ASSIGN: i16 = 13;
const ECL_OPCODE_INT_REMAINDER_ASSIGN: i16 = 14;
const ECL_OPCODE_FLOAT_ADD_ASSIGN: i16 = 15;
const ECL_OPCODE_FLOAT_SUBTRACT_ASSIGN: i16 = 16;
const ECL_OPCODE_FLOAT_MULTIPLY_ASSIGN: i16 = 17;
const ECL_OPCODE_FLOAT_DIVIDE_ASSIGN: i16 = 18;
const ECL_OPCODE_FLOAT_REMAINDER_ASSIGN: i16 = 19;
const ECL_OPCODE_INT_ADD: i16 = 20;
const ECL_OPCODE_INT_SUBTRACT: i16 = 21;
const ECL_OPCODE_INT_MULTIPLY: i16 = 22;
const ECL_OPCODE_INT_DIVIDE: i16 = 23;
const ECL_OPCODE_INT_REMAINDER: i16 = 24;
const ECL_OPCODE_FLOAT_ADD: i16 = 25;
const ECL_OPCODE_FLOAT_SUBTRACT: i16 = 26;
const ECL_OPCODE_FLOAT_MULTIPLY: i16 = 27;
const ECL_OPCODE_FLOAT_DIVIDE: i16 = 28;
const ECL_OPCODE_FLOAT_REMAINDER: i16 = 29;
const ECL_OPCODE_INT_INCREMENT: i16 = 30;
const ECL_OPCODE_INT_DECREMENT: i16 = 31;
const ECL_OPCODE_FLOAT_SINE: i16 = 32;
const ECL_OPCODE_FLOAT_COSINE: i16 = 33;
const ECL_OPCODE_POINT_ANGLE: i16 = 34;
const ECL_OPCODE_INTERPOLATE_VALUE: i16 = 35;
const ECL_OPCODE_INSTALL_INTERPOLATION: i16 = 36;
const ECL_OPCODE_NORMALIZE_ANGLE: i16 = 37;
const ECL_OPCODE_POLAR_TO_CARTESIAN: i16 = 38;
const ECL_OPCODE_POINT_DISTANCE: i16 = 39;
const ECL_COMPARE_INT_EQUAL: i16 = 40;
const ECL_COMPARE_FLOAT_EQUAL: i16 = 41;
const ECL_COMPARE_INT_NOT_EQUAL: i16 = 42;
const ECL_COMPARE_FLOAT_NOT_EQUAL: i16 = 43;
const ECL_COMPARE_INT_LESS: i16 = 44;
const ECL_COMPARE_FLOAT_LESS: i16 = 45;
const ECL_COMPARE_INT_LESS_EQUAL: i16 = 46;
const ECL_COMPARE_FLOAT_LESS_EQUAL: i16 = 47;
const ECL_COMPARE_INT_GREATER: i16 = 48;
const ECL_COMPARE_FLOAT_GREATER: i16 = 49;
const ECL_COMPARE_INT_GREATER_EQUAL: i16 = 50;
const ECL_COMPARE_FLOAT_GREATER_EQUAL: i16 = 51;
const ECL_OPCODE_CALL: i16 = 52;
const ECL_OPCODE_RETURN: i16 = 53;
const ECL_OPCODE_PLAY_PRIMARY_ANM: i16 = 54;
const ECL_OPCODE_SET_PRIMARY_ANM_SEQUENCE: i16 = 55;
const ECL_OPCODE_SET_PRIMARY_ANM_SCRIPTS: i16 = 56;
const ECL_OPCODE_PLAY_ALTERNATE_ANM: i16 = 58;
const ECL_OPCODE_SET_ALTERNATE_ANM_SEQUENCE: i16 = 59;
const ECL_OPCODE_SET_ALTERNATE_ANM_SCRIPTS: i16 = 60;
const ECL_OPCODE_PLAY_SPECIAL_ANM: i16 = 62;
const ECL_OPCODE_SET_POSITION: i16 = 63;
const ECL_OPCODE_INTERPOLATE_TO_WORLD_POINT: i16 = 64;
const ECL_OPCODE_SET_POLAR_MOTION: i16 = 65;
const ECL_OPCODE_MOVE_IN_DIRECTION: i16 = 66;
const ECL_OPCODE_MOVE_WITH_BOUNDARY_BIASED_ANGLE: i16 = 67;
const ECL_OPCODE_SET_AIMED_ANGLE_AND_SPEED: i16 = 68;
const ECL_OPCODE_MOVE_IN_DIRECTION_AIM_IF_UNTIMED: i16 = 69;
const ECL_OPCODE_SET_ANGULAR_VELOCITY: i16 = 70;
const ECL_OPCODE_SET_ACCELERATION: i16 = 71;
const ECL_OPCODE_ORBIT_AROUND_POINT: i16 = 72;
const ECL_OPCODE_ORBIT_AROUND_CURRENT_POSITION: i16 = 73;
const ECL_OPCODE_UPDATE_ORBIT_VELOCITIES: i16 = 74;
const ECL_OPCODE_SET_MOVEMENT_BOUNDS: i16 = 75;
const ECL_OPCODE_DISABLE_MOVEMENT_BOUNDS: i16 = 76;
const ECL_OPCODE_SET_HITBOX_XY: i16 = 77;
const ECL_OPCODE_SET_SECONDARY_XY_SIZE: i16 = 78;
const ECL_OPCODE_SET_INTERACTION_FLAGS: i16 = 79;
const ECL_OPCODE_APPLY_INTERACTION_MASK: i16 = 80;
const ECL_OPCODE_CLEAR_INTERACTION_MASK: i16 = 81;
const ECL_OPCODE_SET_MINIMUM_SHOT_DISTANCE: i16 = 82;
const ECL_OPCODE_SPAWN_ENEMY_AT_SELF: i16 = 83;
const ECL_OPCODE_SPAWN_ENEMY_AT_OFFSET: i16 = 84;
const ECL_OPCODE_RESET_NON_PHOTO_TARGETS: i16 = 85;
const ECL_OPCODE_SHOOT_FAN_AIMED: i16 = 86;
const ECL_OPCODE_SHOOT_RANDOM: i16 = 94;
const ECL_OPCODE_SET_SHOT_INTERVAL: i16 = 95;
const ECL_OPCODE_SET_SHOT_INTERVAL_RANDOM_PHASE: i16 = 96;
const ECL_OPCODE_ENABLE_SHOT_DEFERRAL: i16 = 97;
const ECL_OPCODE_DISABLE_SHOT_DEFERRAL: i16 = 98;
const ECL_OPCODE_SPAWN_PREPARED_BULLET_PATTERN: i16 = 99;
const ECL_OPCODE_SET_SHOT_OFFSET_XY: i16 = 100;
const ECL_OPCODE_SET_BULLET_TRANSFORM: i16 = 101;
const ECL_OPCODE_DESPAWN_BULLETS_AND_LASERS: i16 = 102;
const ECL_OPCODE_SET_BULLET_PATTERN_SOUNDS: i16 = 103;
const ECL_OPCODE_BEGIN_PHOTO_CARD_SESSION: i16 = 104;
const ECL_OPCODE_FINISH_PHOTO_CARD_SESSION: i16 = 105;
const ECL_OPCODE_PLAY_POSITIONED_SOUND: i16 = 106;
const ECL_OPCODE_CALL_REGISTERED_SUBROUTINE: i16 = 107;
const ECL_OPCODE_SET_SUBROUTINE_SLOT: i16 = 108;
const ECL_OPCODE_SET_PHOTO_TARGET_SLOT: i16 = 109;
const ECL_OPCODE_SET_CAPTURE_SUBROUTINE: i16 = 112;
const ECL_OPCODE_SET_ALL_LIFE_VALUES: i16 = 113;
const ECL_OPCODE_SET_COMPLETION_COUNTDOWN: i16 = 114;
const ECL_OPCODE_SCHEDULE_CALL_AT_PHOTO_INDEX: i16 = 115;
const ECL_OPCODE_STORE_PAIR_AND_RESET_ECL_TIMER: i16 = 116;
const ECL_OPCODE_REPLACE_CHILD_CONTEXT: i16 = 117;
const ECL_OPCODE_CALL_EXTENDED_CALLBACK: i16 = 118;
const ECL_OPCODE_SET_PER_FRAME_CALLBACK: i16 = 119;
const ECL_OPCODE_SET_ENEMY_CONTROL_BIT_23: i16 = 120;
const ECL_OPCODE_ADD_SCRIPT_TIME: i16 = 121;
const ECL_OPCODE_QUEUE_ENEMY_VM_INTERRUPT: i16 = 124;
const ECL_OPCODE_SET_CALL_STACK_SUPPRESSION: i16 = 126;
const ECL_OPCODE_COPY_CAPTURE_ID_AND_RESET_ECL_TIMER: i16 = 128;
const ECL_OPCODE_SET_DRAW_GROUP_2_AND_CONTROL_BIT_7: i16 = 130;
const ECL_OPCODE_CONFIGURE_ENEMY_TRAIL: i16 = 131;
const ECL_OPCODE_SET_ENEMY_DRAW_GROUP: i16 = 132;
const ECL_OPCODE_SET_ENEMY_TIMER_4CAC: i16 = 133;
const ECL_OPCODE_SET_ENEMY_VM_ROTATION_Z: i16 = 135;
const ECL_OPCODE_POLAR_TO_CARTESIAN_Y_THEN_X: i16 = 136;
const ECL_OPCODE_RANDOM_ANGLE_BY_HORIZONTAL_REGION: i16 = 137;
const ECL_OPCODE_SET_ENEMY_CONTROL_BIT_28: i16 = 138;
const ECL_OPCODE_SET_PHASE_STARTING_LIFE: i16 = 139;
const ECL_OPCODE_SET_SECONDARY_CONTROL_BIT_5: i16 = 140;
const ECL_OPCODE_SET_PHOTO_LIMIT: i16 = 141;
const ECL_OPCODE_SIGNAL_PLAYER_DEATH_TRANSITION_COMPLETE: i16 = 142;
const ECL_OPCODE_SET_PHOTO_MARKER_PULSE: i16 = 143;
const ECL_OPCODE_SPAWN_PHOTO_PULSE: i16 = 144;
const ECL_OPCODE_SPAWN_STRAIGHT_LASER: i16 = 145;
const ECL_OPCODE_SPAWN_STRAIGHT_LASER_AIMED: i16 = 146;
const ECL_OPCODE_SPAWN_ROTATING_LASER: i16 = 147;
const ECL_OPCODE_SPAWN_ROTATING_LASER_AIMED: i16 = 148;
const ECL_OPCODE_SET_PHOTO_SCORE_MULTIPLIER: i16 = 149;
const ECL_OPCODE_SPAWN_ENEMY_VM_AT_WORLD: i16 = 150;
const ECL_OPCODE_STORE_ENEMY_WORLD_VM_HANDLE: i16 = 151;
const ECL_OPCODE_INTERRUPT_STORED_ENEMY_VM: i16 = 152;
const ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER: i16 = 153;
const ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER_AIMED: i16 = 154;
const ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER: i16 = 155;
const ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_AIMED: i16 = 156;
const ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_FAST_EXTENSION: i16 = 157;
const ECL_OPCODE_SET_ATTACHED_VM_FOLLOW_FROZEN: i16 = 158;

const ECL_ANGLE_REGION_LEFT_X: f32 = 96.0;
const ECL_ANGLE_REGION_RIGHT_X: f32 = 288.0;
const ECL_SPAWNED_ENEMY_LIFE: i32 = 10;

// Operand selector constants (`ecl/EclOperands.hpp`).
const ECL_LOCAL_INT0: i32 = 0x2710;
const ECL_LOCAL_FLOAT0: i32 = 0x2718;
const ECL_LOCAL_EXTRA_INT0: i32 = 0x2724;
const ECL_LOCAL_EXTRA_FLOAT0: i32 = 0x275d;
const ECL_RANDOM_U31: i32 = 0x2720;
const ECL_RANDOM_F32: i32 = 0x2721;
const ECL_RANDOM_I32: i32 = 0x2722;
const ECL_RANDOM_F32_SIGNED: i32 = 0x2723;
const ECL_RANDOM_ANGLE: i32 = 0x2751;
const ECL_ENEMY_POSITION_X: i32 = 0x272a;
const ECL_PLAYER_POSITION_X: i32 = 0x272d;
const ECL_ANGLE_TO_PLAYER: i32 = 0x2730;
const ECL_ENEMY_TIMER: i32 = 0x2731;
const ECL_DISTANCE_TO_PLAYER: i32 = 0x2732;
const ECL_ENEMY_LIFE: i32 = 0x2733;
const ECL_CALL_PARAMETER_INT0: i32 = 0x2734;
const ECL_CALL_PARAMETER_FLOAT0: i32 = 0x2738;
const ECL_MANAGER_PARAMETER_INT0: i32 = 0x273c;
const ECL_MANAGER_PARAMETER_FLOAT0: i32 = 0x2740;
const ECL_ENEMY_MOVEMENT_ANGLE: i32 = 0x2744;
const ECL_ENEMY_ANGULAR_VELOCITY: i32 = 0x2745;
const ECL_ENEMY_SPEED: i32 = 0x2746;
const ECL_ENEMY_ACCELERATION: i32 = 0x2747;
const ECL_ENEMY_ORBIT_RADIUS: i32 = 0x2748;
const ECL_ENEMY_INTERPOLATION_ORIGIN_X: i32 = 0x2749;
const ECL_ENEMY_ORBIT_ANGLE: i32 = 0x274c;
const ECL_ENEMY_ORBIT_ANGULAR_VELOCITY: i32 = 0x274d;
const ECL_ENEMY_INTERPOLATION_DELTA_X: i32 = 0x274e;
const ECL_ENEMY_POSITION_DELTA_X: i32 = 0x2754;
const ECL_ENEMY_OPAQUE_INT_2C50: i32 = 0x2752;
const ECL_PHOTO_TARGET_SLOT: i32 = 0x2753;
const ECL_SCHEDULED_PHOTO_INDEX0: i32 = 0x2757;
const ECL_ENEMY_ITEM_DROP_TYPE: i32 = 0x275b;
const ECL_ENEMY_SCORE: i32 = 0x275c;
const ECL_PLAYER_PHOTO_INDEX: i32 = 0x2761;
const ECL_FIRST_PHOTO_TARGET_WORLD_X: i32 = 0x2762;
const ECL_FIRST_PHOTO_TARGET_WORLD_Y: i32 = 0x2763;
const ECL_PLAYER_PHOTOS_TAKEN: i32 = 0x2764;
const ECL_SHOT_ANGLE_TO_PLAYER: i32 = 0x2765;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Main,
    Child(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flow {
    Advance,
    Redispatch,
    Restart,
    RetireChild,
    Terminate,
}

pub struct EclRunner<'a> {
    pub world: &'a mut PhotoWorld,
    pub enemy: &'a mut PhotoEnemy,
    ctx: EnemyEclContext,
    stack: Vec<EnemyEclContext>,
    depth: i16,
    owner: Owner,
    active_child_index: i32,
    overlay: BTreeMap<usize, u32>,
    ins: Option<usize>,
    ins_offset: usize,
    header: EclInstructionHeader,
}

/// Runs the enemy's active ECL context for one frame or spawn invocation.
/// Returns `false` when execution ends in `ECL_OPCODE_TERMINATE`.
pub fn run_ecl(world: &mut PhotoWorld, enemy: &mut PhotoEnemy) -> bool {
    let ctx = std::mem::take(&mut enemy.main_ecl_context);
    let stack = std::mem::take(&mut enemy.call_stack);
    let depth = enemy.main_ecl_call_stack_depth;
    let runner = EclRunner {
        world,
        enemy,
        ctx,
        stack,
        depth,
        owner: Owner::Main,
        active_child_index: -1,
        overlay: BTreeMap::new(),
        ins: None,
        ins_offset: 0,
        header: EclInstructionHeader {
            offset: 0,
            time: 0,
            opcode: 0,
            next_offset: 0,
            reserved_08: 0,
            difficulty_mask: 0,
            operand_flags: 0,
        },
    };
    runner.run()
}

impl<'a> EclRunner<'a> {
    fn raw_bits(&self, idx: usize) -> u32 {
        let off = self.ins_offset + 12 + idx * 4;
        if let Some(&v) = self.overlay.get(&off) {
            return v;
        }
        self.world
            .enemies
            .ecl_file
            .as_ref()
            .and_then(|f| f.raw.get(off..off + 4))
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
            .unwrap_or(0)
    }

    fn raw_i32(&self, idx: usize) -> i32 {
        self.raw_bits(idx) as i32
    }

    fn raw_f32(&self, idx: usize) -> f32 {
        f32::from_bits(self.raw_bits(idx))
    }

    fn raw_operand_bytes(&self, start: usize, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            out.push(*self.world.enemies.ecl_file.as_ref().and_then(|f| f.raw.get(start + i)).unwrap_or(&0));
        }
        out
    }

    fn read_int(&mut self, idx: usize) -> i32 {
        let raw = self.raw_i32(idx);
        if idx < 16 && (self.header.operand_flags & (1 << idx)) != 0 {
            self.resolve_int(raw)
        } else {
            raw
        }
    }

    fn read_float(&mut self, idx: usize) -> f32 {
        let raw = self.raw_f32(idx);
        if idx < 16 && (self.header.operand_flags & (1 << idx)) != 0 {
            self.resolve_float(raw)
        } else {
            raw
        }
    }

    fn write_int(&mut self, idx: usize, value: i32) {
        if idx < 16 && (self.header.operand_flags & (1 << idx)) != 0 {
            let selector = self.raw_i32(idx);
            if self.write_int_selector(selector, value) {
                return;
            }
        }
        let off = self.ins_offset + 12 + idx * 4;
        self.overlay.insert(off, value as u32);
    }

    fn write_float(&mut self, idx: usize, value: f32) {
        if idx < 16 && (self.header.operand_flags & (1 << idx)) != 0 {
            let selector = self.raw_f32(idx) as i32;
            if self.write_float_selector(selector, value) {
                return;
            }
        }
        let off = self.ins_offset + 12 + idx * 4;
        self.overlay.insert(off, value.to_bits());
    }

    fn write_int_selector(&mut self, selector: i32, value: i32) -> bool {
        if (ECL_LOCAL_INT0..ECL_LOCAL_INT0 + 8).contains(&selector) {
            self.ctx.script_state.int_variables[(selector - ECL_LOCAL_INT0) as usize] = value;
            return true;
        }
        if (ECL_CALL_PARAMETER_INT0..ECL_CALL_PARAMETER_INT0 + 4).contains(&selector) {
            self.ctx.script_state.call_parameters.ints[(selector - ECL_CALL_PARAMETER_INT0) as usize] = value;
            return true;
        }
        if (ECL_LOCAL_EXTRA_INT0..ECL_LOCAL_EXTRA_INT0 + 4).contains(&selector) {
            self.ctx.script_state.extra_int_variables[(selector - ECL_LOCAL_EXTRA_INT0) as usize] = value;
            return true;
        }
        if (ECL_MANAGER_PARAMETER_INT0..ECL_MANAGER_PARAMETER_INT0 + 4).contains(&selector) {
            self.world.enemies.call_parameters.ints[(selector - ECL_MANAGER_PARAMETER_INT0) as usize] = value;
            return true;
        }
        match selector {
            ECL_ENEMY_TIMER => {
                self.enemy.ecl_timer.current = value;
                true
            }
            ECL_ENEMY_LIFE => {
                self.enemy.life = value;
                true
            }
            ECL_ENEMY_ITEM_DROP_TYPE => {
                self.enemy.item_drop_type = value;
                true
            }
            ECL_ENEMY_SCORE => {
                self.enemy.score = value;
                true
            }
            _ => false,
        }
    }

    fn write_float_selector(&mut self, selector: i32, value: f32) -> bool {
        if (ECL_LOCAL_FLOAT0..ECL_LOCAL_FLOAT0 + 8).contains(&selector) {
            self.ctx.script_state.float_variables[(selector - ECL_LOCAL_FLOAT0) as usize] = value;
            return true;
        }
        if (ECL_CALL_PARAMETER_FLOAT0..ECL_CALL_PARAMETER_FLOAT0 + 4).contains(&selector) {
            self.ctx.script_state.call_parameters.floats[(selector - ECL_CALL_PARAMETER_FLOAT0) as usize] = value;
            return true;
        }
        if (ECL_LOCAL_EXTRA_FLOAT0..ECL_LOCAL_EXTRA_FLOAT0 + 4).contains(&selector) {
            self.ctx.script_state.extra_float_variables[(selector - ECL_LOCAL_EXTRA_FLOAT0) as usize] = value;
            return true;
        }
        if (ECL_MANAGER_PARAMETER_FLOAT0..ECL_MANAGER_PARAMETER_FLOAT0 + 4).contains(&selector) {
            self.world.enemies.call_parameters.floats[(selector - ECL_MANAGER_PARAMETER_FLOAT0) as usize] = value;
            return true;
        }
        if (ECL_PLAYER_POSITION_X..ECL_PLAYER_POSITION_X + 3).contains(&selector) {
            match selector - ECL_PLAYER_POSITION_X {
                0 => self.world.player.player_position.x = value,
                1 => self.world.player.player_position.y = value,
                _ => self.world.player.player_position.z = value,
            }
            return true;
        }
        if (ECL_ENEMY_INTERPOLATION_ORIGIN_X..ECL_ENEMY_INTERPOLATION_ORIGIN_X + 3).contains(&selector) {
            match selector - ECL_ENEMY_INTERPOLATION_ORIGIN_X {
                0 => self.enemy.movement_interpolation_origin.x = value,
                1 => self.enemy.movement_interpolation_origin.y = value,
                _ => self.enemy.movement_interpolation_origin.z = value,
            }
            return true;
        }
        if (ECL_ENEMY_INTERPOLATION_DELTA_X..ECL_ENEMY_INTERPOLATION_DELTA_X + 3).contains(&selector) {
            match selector - ECL_ENEMY_INTERPOLATION_DELTA_X {
                0 => self.enemy.movement_interpolation_delta.x = value,
                1 => self.enemy.movement_interpolation_delta.y = value,
                _ => self.enemy.movement_interpolation_delta.z = value,
            }
            return true;
        }
        match selector {
            ECL_ENEMY_POSITION_X => self.enemy.position.x = value,
            x if (ECL_ENEMY_POSITION_X..ECL_ENEMY_POSITION_X + 3).contains(&x) => {
                if x - ECL_ENEMY_POSITION_X == 1 {
                    self.enemy.position.y = value;
                } else {
                    self.enemy.position.z = value;
                }
            }
            ECL_ENEMY_MOVEMENT_ANGLE => self.enemy.movement_angle = value,
            ECL_ENEMY_ANGULAR_VELOCITY => self.enemy.angular_velocity = value,
            ECL_ENEMY_SPEED => self.enemy.speed = value,
            ECL_ENEMY_ACCELERATION => self.enemy.acceleration = value,
            ECL_ENEMY_ORBIT_RADIUS => self.enemy.orbit_radius = value,
            ECL_ENEMY_ORBIT_ANGLE => self.enemy.orbit_angle = value,
            ECL_ENEMY_ORBIT_ANGULAR_VELOCITY => self.enemy.orbit_angular_velocity = value,
            _ => return false,
        }
        true
    }

    fn resolve_int(&mut self, operand: i32) -> i32 {
        if (ECL_LOCAL_INT0..ECL_LOCAL_INT0 + 8).contains(&operand) {
            return self.ctx.script_state.int_variables[(operand - ECL_LOCAL_INT0) as usize];
        }
        if (ECL_CALL_PARAMETER_INT0..ECL_CALL_PARAMETER_INT0 + 4).contains(&operand) {
            return self.ctx.script_state.call_parameters.ints[(operand - ECL_CALL_PARAMETER_INT0) as usize];
        }
        if (ECL_LOCAL_EXTRA_INT0..ECL_LOCAL_EXTRA_INT0 + 4).contains(&operand) {
            return self.ctx.script_state.extra_int_variables[(operand - ECL_LOCAL_EXTRA_INT0) as usize];
        }
        if (ECL_LOCAL_FLOAT0..ECL_LOCAL_FLOAT0 + 8).contains(&operand) {
            return self.ctx.script_state.float_variables[(operand - ECL_LOCAL_FLOAT0) as usize] as i32;
        }
        if (ECL_CALL_PARAMETER_FLOAT0..ECL_CALL_PARAMETER_FLOAT0 + 4).contains(&operand) {
            return self.ctx.script_state.call_parameters.floats[(operand - ECL_CALL_PARAMETER_FLOAT0) as usize] as i32;
        }
        if (ECL_LOCAL_EXTRA_FLOAT0..ECL_LOCAL_EXTRA_FLOAT0 + 4).contains(&operand) {
            return self.ctx.script_state.extra_float_variables[(operand - ECL_LOCAL_EXTRA_FLOAT0) as usize] as i32;
        }
        if (ECL_MANAGER_PARAMETER_INT0..ECL_MANAGER_PARAMETER_INT0 + 4).contains(&operand) {
            return self.world.enemies.call_parameters.ints[(operand - ECL_MANAGER_PARAMETER_INT0) as usize];
        }
        if (ECL_MANAGER_PARAMETER_FLOAT0..ECL_MANAGER_PARAMETER_FLOAT0 + 4).contains(&operand) {
            return self.world.enemies.call_parameters.floats[(operand - ECL_MANAGER_PARAMETER_FLOAT0) as usize] as i32;
        }
        if (ECL_ANGLE_TO_PLAYER..=ECL_DISTANCE_TO_PLAYER).contains(&operand) && operand == ECL_ANGLE_TO_PLAYER {
            return self.world.player.angle_from_point(self.enemy.world_position) as i32;
        }
        if (ECL_PLAYER_POSITION_X..ECL_PLAYER_POSITION_X + 3).contains(&operand) {
            let p = self.world.player.player_position;
            return match operand - ECL_PLAYER_POSITION_X {
                0 => p.x as i32,
                1 => p.y as i32,
                _ => p.z as i32,
            };
        }
        if (ECL_ENEMY_INTERPOLATION_ORIGIN_X..ECL_ENEMY_INTERPOLATION_ORIGIN_X + 3).contains(&operand) {
            let p = self.enemy.movement_interpolation_origin;
            return match operand - ECL_ENEMY_INTERPOLATION_ORIGIN_X {
                0 => p.x as i32,
                1 => p.y as i32,
                _ => p.z as i32,
            };
        }
        if (ECL_ENEMY_INTERPOLATION_DELTA_X..ECL_ENEMY_INTERPOLATION_DELTA_X + 3).contains(&operand) {
            let p = self.enemy.movement_interpolation_delta;
            return match operand - ECL_ENEMY_INTERPOLATION_DELTA_X {
                0 => p.x as i32,
                1 => p.y as i32,
                _ => p.z as i32,
            };
        }
        if (ECL_ENEMY_POSITION_DELTA_X..ECL_ENEMY_POSITION_DELTA_X + 3).contains(&operand) {
            let p = self.enemy.position_delta;
            return match operand - ECL_ENEMY_POSITION_DELTA_X {
                0 => p.x as i32,
                1 => p.y as i32,
                _ => p.z as i32,
            };
        }
        if (ECL_SCHEDULED_PHOTO_INDEX0..ECL_SCHEDULED_PHOTO_INDEX0 + 4).contains(&operand) {
            return self.enemy.ecl_schedule.photo_indices[(operand - ECL_SCHEDULED_PHOTO_INDEX0) as usize];
        }
        match operand {
            ECL_RANDOM_U31 => (self.world.anm.rng.next_u32() & 0x7fff_ffff) as i32,
            ECL_RANDOM_F32 => self.world.anm.rng.next_f32() as i32,
            ECL_RANDOM_I32 => self.world.anm.rng.next_u32() as i32,
            ECL_RANDOM_F32_SIGNED => self.world.anm.rng.next_f32_signed() as i32,
            ECL_ENEMY_TIMER => self.enemy.ecl_timer.current,
            ECL_ENEMY_LIFE => self.enemy.life,
            ECL_ENEMY_OPAQUE_INT_2C50 => self.enemy.unknown_2c50,
            ECL_PHOTO_TARGET_SLOT => i32::from(self.enemy.photo_target_slot),
            ECL_ENEMY_ITEM_DROP_TYPE => self.enemy.item_drop_type,
            ECL_ENEMY_SCORE => self.enemy.score,
            ECL_ANGLE_TO_PLAYER => self.world.player.angle_from_point(self.enemy.world_position) as i32,
            ECL_DISTANCE_TO_PLAYER => {
                let delta = self.world.player.player_position.sub(self.enemy.world_position);
                delta.length() as i32
            }
            ECL_PLAYER_PHOTO_INDEX => self.world.player.camera.photo_index,
            ECL_PLAYER_PHOTOS_TAKEN => self.world.player.camera.photos_taken,
            ECL_FIRST_PHOTO_TARGET_WORLD_X => self.first_photo_target_world().x as i32,
            ECL_FIRST_PHOTO_TARGET_WORLD_Y => self.first_photo_target_world().y as i32,
            ECL_ENEMY_POSITION_X => self.enemy.world_position.x as i32,
            val if val == ECL_ENEMY_POSITION_X + 1 => self.enemy.world_position.y as i32,
            val if val == ECL_ENEMY_POSITION_X + 2 => self.enemy.world_position.z as i32,
            ECL_ENEMY_MOVEMENT_ANGLE => self.enemy.movement_angle as i32,
            ECL_ENEMY_ANGULAR_VELOCITY => self.enemy.angular_velocity as i32,
            ECL_ENEMY_SPEED => self.enemy.speed as i32,
            ECL_ENEMY_ACCELERATION => self.enemy.acceleration as i32,
            ECL_ENEMY_ORBIT_RADIUS => self.enemy.orbit_radius as i32,
            ECL_ENEMY_ORBIT_ANGLE => self.enemy.orbit_angle as i32,
            ECL_ENEMY_ORBIT_ANGULAR_VELOCITY => self.enemy.orbit_angular_velocity as i32,
            _ => operand,
        }
    }

    fn first_photo_target_world(&self) -> Float3 {
        self.world
            .enemies
            .photo_targets
            .iter()
            .find_map(|t| *t)
            .and_then(|idx| self.world.enemies.enemy_pool.get(idx))
            .map(|e| e.world_position)
            .unwrap_or(Float3::ZERO)
    }

    fn resolve_float(&mut self, operand: f32) -> f32 {
        let code = operand as i32;
        if (ECL_LOCAL_INT0..ECL_LOCAL_INT0 + 8).contains(&code) {
            return self.ctx.script_state.int_variables[(code - ECL_LOCAL_INT0) as usize] as f32;
        }
        if (ECL_CALL_PARAMETER_INT0..ECL_CALL_PARAMETER_INT0 + 4).contains(&code) {
            return self.ctx.script_state.call_parameters.ints[(code - ECL_CALL_PARAMETER_INT0) as usize] as f32;
        }
        if (ECL_LOCAL_EXTRA_INT0..ECL_LOCAL_EXTRA_INT0 + 4).contains(&code) {
            return self.ctx.script_state.extra_int_variables[(code - ECL_LOCAL_EXTRA_INT0) as usize] as f32;
        }
        if (ECL_LOCAL_FLOAT0..ECL_LOCAL_FLOAT0 + 8).contains(&code) {
            return self.ctx.script_state.float_variables[(code - ECL_LOCAL_FLOAT0) as usize];
        }
        if (ECL_CALL_PARAMETER_FLOAT0..ECL_CALL_PARAMETER_FLOAT0 + 4).contains(&code) {
            return self.ctx.script_state.call_parameters.floats[(code - ECL_CALL_PARAMETER_FLOAT0) as usize];
        }
        if (ECL_LOCAL_EXTRA_FLOAT0..ECL_LOCAL_EXTRA_FLOAT0 + 4).contains(&code) {
            return self.ctx.script_state.extra_float_variables[(code - ECL_LOCAL_EXTRA_FLOAT0) as usize];
        }
        if (ECL_MANAGER_PARAMETER_INT0..ECL_MANAGER_PARAMETER_INT0 + 4).contains(&code) {
            return self.world.enemies.call_parameters.ints[(code - ECL_MANAGER_PARAMETER_INT0) as usize] as f32;
        }
        if (ECL_MANAGER_PARAMETER_FLOAT0..ECL_MANAGER_PARAMETER_FLOAT0 + 4).contains(&code) {
            return self.world.enemies.call_parameters.floats[(code - ECL_MANAGER_PARAMETER_FLOAT0) as usize];
        }
        if (ECL_PLAYER_POSITION_X..ECL_PLAYER_POSITION_X + 3).contains(&code) {
            let p = self.world.player.player_position;
            return match code - ECL_PLAYER_POSITION_X {
                0 => p.x,
                1 => p.y,
                _ => p.z,
            };
        }
        if (ECL_ENEMY_INTERPOLATION_ORIGIN_X..ECL_ENEMY_INTERPOLATION_ORIGIN_X + 3).contains(&code) {
            let p = self.enemy.movement_interpolation_origin;
            return match code - ECL_ENEMY_INTERPOLATION_ORIGIN_X {
                0 => p.x,
                1 => p.y,
                _ => p.z,
            };
        }
        if (ECL_ENEMY_INTERPOLATION_DELTA_X..ECL_ENEMY_INTERPOLATION_DELTA_X + 3).contains(&code) {
            let p = self.enemy.movement_interpolation_delta;
            return match code - ECL_ENEMY_INTERPOLATION_DELTA_X {
                0 => p.x,
                1 => p.y,
                _ => p.z,
            };
        }
        if (ECL_ENEMY_POSITION_DELTA_X..ECL_ENEMY_POSITION_DELTA_X + 3).contains(&code) {
            let p = self.enemy.position_delta;
            return match code - ECL_ENEMY_POSITION_DELTA_X {
                0 => p.x,
                1 => p.y,
                _ => p.z,
            };
        }
        if (ECL_SCHEDULED_PHOTO_INDEX0..ECL_SCHEDULED_PHOTO_INDEX0 + 4).contains(&code) {
            return self.enemy.ecl_schedule.photo_indices[(code - ECL_SCHEDULED_PHOTO_INDEX0) as usize] as f32;
        }
        match code {
            ECL_RANDOM_U31 => (self.world.anm.rng.next_u32() & 0x7fff_ffff) as f32,
            ECL_RANDOM_F32 => self.world.anm.rng.next_f32(),
            ECL_RANDOM_I32 => self.world.anm.rng.next_u32() as i32 as f32,
            ECL_RANDOM_F32_SIGNED => self.world.anm.rng.next_f32_signed(),
            ECL_RANDOM_ANGLE => {
                self.world.anm.rng.next_f32() * fmath::TWO_PI - fmath::PI
            }
            ECL_ENEMY_TIMER => self.enemy.ecl_timer.current as f32,
            ECL_ENEMY_LIFE => self.enemy.life as f32,
            ECL_ENEMY_ITEM_DROP_TYPE => self.enemy.item_drop_type as f32,
            ECL_ENEMY_SCORE => self.enemy.score as f32,
            ECL_ENEMY_POSITION_X => self.enemy.world_position.x,
            val if val == ECL_ENEMY_POSITION_X + 1 => self.enemy.world_position.y,
            val if val == ECL_ENEMY_POSITION_X + 2 => self.enemy.world_position.z,
            ECL_ANGLE_TO_PLAYER => self.world.player.angle_from_point(self.enemy.world_position),
            ECL_SHOT_ANGLE_TO_PLAYER => {
                let p = self.enemy.world_position.add(self.enemy.shoot_offset);
                self.world.player.angle_from_point(p)
            }
            ECL_DISTANCE_TO_PLAYER => {
                self.world.player.player_position.sub(self.enemy.world_position).length()
            }
            ECL_PLAYER_PHOTO_INDEX => self.world.player.camera.photo_index as f32,
            ECL_PLAYER_PHOTOS_TAKEN => self.world.player.camera.photos_taken as f32,
            ECL_FIRST_PHOTO_TARGET_WORLD_X => self.first_photo_target_world().x,
            ECL_FIRST_PHOTO_TARGET_WORLD_Y => self.first_photo_target_world().y,
            ECL_ENEMY_MOVEMENT_ANGLE => self.enemy.movement_angle,
            ECL_ENEMY_ANGULAR_VELOCITY => self.enemy.angular_velocity,
            ECL_ENEMY_SPEED => self.enemy.speed,
            ECL_ENEMY_ACCELERATION => self.enemy.acceleration,
            ECL_ENEMY_ORBIT_RADIUS => self.enemy.orbit_radius,
            ECL_ENEMY_ORBIT_ANGLE => self.enemy.orbit_angle,
            ECL_ENEMY_ORBIT_ANGULAR_VELOCITY => self.enemy.orbit_angular_velocity,
            ECL_PHOTO_TARGET_SLOT => self.enemy.photo_target_slot as f32,
            ECL_ENEMY_OPAQUE_INT_2C50 => self.enemy.unknown_2c50 as f32,
            _ => operand,
        }
    }

    fn advance_from(&self, offset: usize) -> Option<usize> {
        let header = self.world.enemies.ecl_file.as_ref()?.instruction_at(offset)?;
        header.next().or(None)
    }

    fn current_header(&self) -> Option<EclInstructionHeader> {
        let off = self.ins?;
        self.world.enemies.ecl_file.as_ref()?.instruction_at(off)
    }

    fn initialize_ctx_for_world(world: &PhotoWorld, ctx: &mut EnemyEclContext, sub_id: i16) {
        if sub_id < 0 {
            return;
        }
        let Some(off) = world
            .enemies
            .ecl_file
            .as_ref()
            .and_then(|f| f.subroutine_offset(sub_id))
        else {
            return;
        };
        ctx.current_instr = Some(off);
        ctx.time.initialize();
        ctx.secondary_time.initialize();
        ctx.sub_id = sub_id;
    }

    fn initialize_active_ctx(&mut self, sub_id: i16) {
        let off = if sub_id >= 0 {
            self.world
                .enemies
                .ecl_file
                .as_ref()
                .and_then(|f| f.subroutine_offset(sub_id))
        } else {
            None
        };
        if sub_id < 0 {
            return;
        }
        if let Some(off) = off {
            self.ctx.current_instr = Some(off);
            self.ctx.time.initialize();
            self.ctx.secondary_time.initialize();
            self.ctx.sub_id = sub_id;
        }
    }

    fn save_active(&mut self) {
        let ctx = std::mem::take(&mut self.ctx);
        let stack = std::mem::take(&mut self.stack);
        match self.owner {
            Owner::Main => {
                self.enemy.main_ecl_context = ctx;
                self.enemy.call_stack = stack;
                self.enemy.main_ecl_call_stack_depth = self.depth;
            }
            Owner::Child(idx) => {
                if let Some(Some(block)) = self.enemy.child_ecl_blocks.get_mut(idx) {
                    block.ecl_context = ctx;
                    block.call_stack = stack;
                    block.call_stack_depth = self.depth;
                }
            }
        }
    }

    fn load_main(&mut self) {
        self.ctx = std::mem::take(&mut self.enemy.main_ecl_context);
        self.stack = std::mem::take(&mut self.enemy.call_stack);
        self.depth = self.enemy.main_ecl_call_stack_depth;
        self.owner = Owner::Main;
    }

    fn enter_registered_subroutine(&mut self) {
        let pending = self.enemy.pending_ecl_subroutine_index;
        self.enemy.pending_ecl_subroutine_index = PHOTO_ENEMY_NO_SUBROUTINE;
        let ret = self.ins.and_then(|off| self.advance_from(off));
        self.ctx.current_instr = ret;
        let suppress = self.enemy.control.suppress_ecl_call_stack;
        if !suppress {
            let copy = if matches!(self.owner, Owner::Main) {
                self.ctx.clone()
            } else {
                self.enemy.main_ecl_context.clone()
            };
            let idx = self.depth.max(0) as usize;
            if idx < ENEMY_ECL_CALL_STACK_DEPTH {
                while self.stack.len() <= idx {
                    self.stack.push(EnemyEclContext::default());
                }
                self.stack[idx] = copy;
            }
        }
        if pending >= 0 {
            let sub = self
                .enemy
                .ecl_subroutine_ids
                .get(pending as usize)
                .copied()
                .unwrap_or(PHOTO_ENEMY_NO_SUBROUTINE);
            if matches!(self.owner, Owner::Main) {
                self.initialize_active_ctx(sub);
            } else {
                let mut main = std::mem::take(&mut self.enemy.main_ecl_context);
                Self::initialize_ctx_for_world(self.world, &mut main, sub);
                self.enemy.main_ecl_context = main;
            }
        }
        if !suppress && self.depth < ENEMY_ECL_CALL_STACK_DEPTH as i16 - 1 {
            self.depth += 1;
        }
    }

    fn dispatch_shot_from(&mut self, shot_base: usize, flags: u16) {
        if self.enemy.minimum_player_distance_squared > 0.0 {
            let dx = self.enemy.world_position.x - self.world.player.player_position.x;
            let dy = self.enemy.world_position.y - self.world.player.player_position.y;
            if dx * dx + dy * dy < self.enemy.minimum_player_distance_squared {
                return;
            }
        }
        // Capture operands before borrowing the descriptor mutably.
        let raw = |this: &Self, off: usize| -> u32 {
            this.world
                .enemies
                .ecl_file
                .as_ref()
                .and_then(|f| f.raw.get(shot_base + off..shot_base + off + 4))
                .and_then(|b| b.try_into().ok())
                .map(u32::from_le_bytes)
                .unwrap_or(0)
        };
        let raw_type = raw(self, 0) as i16;
        let raw_color = raw(self, 2) as i16;
        let raw_count1 = raw(self, 4) as i32;
        let raw_count2 = raw(self, 8) as i32;
        let raw_speed1 = f32::from_bits(raw(self, 12));
        let raw_speed2 = f32::from_bits(raw(self, 16));
        let raw_angle = f32::from_bits(raw(self, 20));
        let raw_angle_step = f32::from_bits(raw(self, 24));
        let transform_flags = raw(self, 28);
        let bullet_type = if flags & 1 != 0 {
            self.resolve_int(i32::from(raw_type)) as i16
        } else {
            raw_type
        };
        let color = if flags & 2 != 0 {
            self.resolve_int(i32::from(raw_color)) as i16
        } else {
            raw_color
        };
        let count1 = if flags & 4 != 0 {
            self.resolve_int(raw_count1) as i16
        } else {
            raw_count1 as i16
        };
        let count2 = if flags & 8 != 0 {
            self.resolve_int(raw_count2) as i16
        } else {
            raw_count2 as i16
        };
        let speed1 = if flags & 16 != 0 {
            self.resolve_float(raw_speed1)
        } else {
            raw_speed1
        };
        let speed2 = if flags & 32 != 0 {
            self.resolve_float(raw_speed2)
        } else {
            raw_speed2
        };
        let angle = if flags & 64 != 0 {
            self.resolve_float(raw_angle)
        } else {
            raw_angle
        };
        let angle_step = if flags & 128 != 0 {
            self.resolve_float(raw_angle_step)
        } else {
            raw_angle_step
        };
        let aim_mode = (self.header.opcode - ECL_OPCODE_SHOOT_FAN_AIMED) as u16;
        let position = self.enemy.world_position.add(self.enemy.shoot_offset);
        let descriptor = &mut self.enemy.bullet_spawn_descriptor;
        descriptor.position = position;
        descriptor.bullet_type = bullet_type;
        descriptor.aim_mode = aim_mode;
        descriptor.count1 = count1;
        descriptor.count2 = count2;
        descriptor.angle = angle;
        descriptor.speed1 = speed1;
        descriptor.angle_step = angle_step;
        descriptor.speed2 = speed2;
        descriptor.unknown1fa = 0;
        descriptor.transform_flags = transform_flags;
        descriptor.color = color;
        let desc = descriptor.clone();
        self.world.spawn_bullet_pattern(&desc);
    }

    fn dispatch_pending_shot(&mut self) {
        let shot = self.enemy.pending_shot_instruction;
        let Some(header) = shot.header else {
            return;
        };
        let flags = header.operand_flags;
        let bullet_type = if flags & 1 != 0 {
            self.resolve_int(i32::from(shot.bullet_type)) as i16
        } else {
            shot.bullet_type
        };
        let color = if flags & 2 != 0 {
            self.resolve_int(i32::from(shot.color)) as i16
        } else {
            shot.color
        };
        let count1 = if flags & 4 != 0 {
            self.resolve_int(shot.count1) as i16
        } else {
            shot.count1 as i16
        };
        let count2 = if flags & 8 != 0 {
            self.resolve_int(shot.count2) as i16
        } else {
            shot.count2 as i16
        };
        let speed1 = if flags & 16 != 0 {
            self.resolve_float(shot.speed1)
        } else {
            shot.speed1
        };
        let speed2 = if flags & 32 != 0 {
            self.resolve_float(shot.speed2)
        } else {
            shot.speed2
        };
        let angle = if flags & 64 != 0 {
            self.resolve_float(shot.angle)
        } else {
            shot.angle
        };
        let angle_step = if flags & 128 != 0 {
            self.resolve_float(shot.angle_step)
        } else {
            shot.angle_step
        };
        if self.enemy.minimum_player_distance_squared > 0.0 {
            let dx = self.enemy.world_position.x - self.world.player.player_position.x;
            let dy = self.enemy.world_position.y - self.world.player.player_position.y;
            if dx * dx + dy * dy < self.enemy.minimum_player_distance_squared {
                return;
            }
        }
        let aim_mode = (header.opcode - ECL_OPCODE_SHOOT_FAN_AIMED) as u16;
        let position = self.enemy.world_position.add(self.enemy.shoot_offset);
        let descriptor = &mut self.enemy.bullet_spawn_descriptor;
        descriptor.position = position;
        descriptor.bullet_type = bullet_type;
        descriptor.aim_mode = aim_mode;
        descriptor.count1 = count1;
        descriptor.count2 = count2;
        descriptor.angle = angle;
        descriptor.speed1 = speed1;
        descriptor.angle_step = angle_step;
        descriptor.speed2 = speed2;
        descriptor.unknown1fa = 0;
        descriptor.transform_flags = shot.transform_flags.unwrap_or(0);
        descriptor.color = color;
        let desc = descriptor.clone();
        self.world.spawn_bullet_pattern(&desc);
    }

    fn update_shot_and_anm(&mut self) {
        if self.enemy.life <= 0 {
            return;
        }
        if self.enemy.shoot_interval_frames > 0 {
            self.enemy.shoot_interval_timer.tick();
            if self.enemy.shoot_interval_timer.current >= self.enemy.shoot_interval_frames {
                self.dispatch_pending_shot();
                self.enemy.shoot_interval_timer.set_value(0);
            }
        }
        if self.enemy.anm_scripts.move_left >= 0 {
            let mut direction = ENEMY_ANM_DIRECTION_IDLE;
            let vx = self.enemy.velocity.x;
            if !self.enemy.control.mirror_movement_x {
                if vx < -PHOTO_ENEMY_TURN_DEAD_ZONE {
                    direction = ENEMY_ANM_DIRECTION_LEFT;
                } else if vx > PHOTO_ENEMY_TURN_DEAD_ZONE {
                    direction = ENEMY_ANM_DIRECTION_RIGHT;
                }
            } else if vx < -PHOTO_ENEMY_TURN_DEAD_ZONE {
                direction = ENEMY_ANM_DIRECTION_RIGHT;
            } else if vx > PHOTO_ENEMY_TURN_DEAD_ZONE {
                direction = ENEMY_ANM_DIRECTION_LEFT;
            }
            if self.enemy.anm_direction != direction {
                let loaded = if self.enemy.control.alternate_anm_bank {
                    self.world.enemies.alternate_enemy_anm
                } else {
                    self.world.enemies.enemy_anm
                };
                let script = match direction {
                    ENEMY_ANM_DIRECTION_IDLE => {
                        if self.enemy.anm_direction == ENEMY_ANM_DIRECTION_UNSET {
                            self.enemy.anm_scripts.idle_initial
                        } else if self.enemy.anm_direction == ENEMY_ANM_DIRECTION_LEFT {
                            self.enemy.anm_scripts.idle_from_left
                        } else {
                            self.enemy.anm_scripts.idle_from_right
                        }
                    }
                    ENEMY_ANM_DIRECTION_LEFT => self.enemy.anm_scripts.move_left,
                    ENEMY_ANM_DIRECTION_RIGHT => self.enemy.anm_scripts.move_right,
                    _ => PHOTO_ENEMY_NO_SUBROUTINE,
                };
                if let Some(loaded) = loaded {
                    let enemy_vm = &mut self.enemy.vm;
                    self.world
                        .anm
                        .start_loaded_script_ref(enemy_vm, loaded, i32::from(script));
                }
                self.enemy.anm_direction = direction;
            }
        }
    }

    fn configure_polar_motion(&mut self) {
        let duration = self.read_int(0);
        let easing = self.read_int(1);
        let angle = fmath::add_normalize_angle(
            self.read_float(2),
            self.enemy.world_position.x * 0.0,
        );
        let speed = self.read_float(3);
        let mut delta = Float3::new(
            fmath::cos_f(angle) * speed * duration as f32,
            fmath::sin_f(angle) * speed * duration as f32,
            0.0,
        );
        if self.enemy.control.mirror_movement_x {
            delta.x = -delta.x;
        }
        self.enemy.movement_interpolation_delta = delta;
        self.enemy.movement_interpolation_origin = self.enemy.world_position;
        self.enemy.movement_timer.set_value(duration);
        self.enemy.movement_duration = duration;
        self.enemy.control.movement_easing = easing;
        self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
    }

    fn configure_relative_motion(&mut self) {
        let duration = self.read_int(0);
        let easing = self.read_int(1);
        let target = Float3::new(self.read_float(2), self.read_float(3), 0.0);
        let mut delta = target.sub(self.enemy.world_position);
        if self.enemy.control.mirror_movement_x {
            delta.x = -delta.x;
        }
        self.enemy.movement_interpolation_delta = delta;
        self.enemy.movement_interpolation_origin = self.enemy.position;
        self.enemy.movement_timer.set_value(duration);
        self.enemy.movement_duration = duration;
        self.enemy.control.movement_easing = easing;
        self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
        self.enemy.velocity = Float3::ZERO;
    }

    fn begin_boundary_aware_move(&mut self) {
        let mut angle = if self.world.player.player_position.x < self.enemy.position.x {
            fmath::add_normalize_angle(
                self.world.anm.rng.next_f32_in_range(fmath::PI / 2.0) + fmath::PI * 0.75,
                0.0,
            )
        } else {
            self.world.anm.rng.next_f32_in_range(fmath::PI / 2.0) - fmath::PI * 0.25
        };
        if self.enemy.position.x < self.enemy.movement_bounds.lower.x + 96.0 {
            if angle > fmath::PI / 2.0 {
                angle = fmath::PI - angle;
            } else if angle < -fmath::PI / 2.0 {
                angle = -fmath::PI - angle;
            }
        }
        if self.enemy.position.x > self.enemy.movement_bounds.upper.x - 96.0 {
            if (0.0..fmath::PI / 2.0).contains(&angle) {
                angle = fmath::PI - self.enemy.movement_angle;
            } else if (-fmath::PI / 2.0..=0.0).contains(&angle) {
                angle = -fmath::PI - angle;
            }
        }
        if self.enemy.position.y < self.enemy.movement_bounds.lower.y + 48.0 && angle < 0.0 {
            angle = -angle;
        }
        if self.enemy.position.y > self.enemy.movement_bounds.upper.y - 48.0 && angle > 0.0 {
            angle = -angle;
        }
        let duration = self.read_int(0);
        if duration <= 0 {
            self.enemy.movement_angle = angle;
            self.enemy.speed = self.read_float(2);
            self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
            self.enemy.movement_duration = 0;
            self.enemy.movement_timer.set_value(0);
        } else {
            let speed = self.read_float(2);
            let duration2 = self.read_int(0);
            let delta = Float3::new(
                fmath::cos_f(angle) * speed * duration2 as f32,
                fmath::sin_f(angle) * speed * duration2 as f32,
                0.0,
            );
            self.enemy.movement_interpolation_delta = delta;
            self.enemy.movement_interpolation_origin = self.enemy.world_position;
            self.enemy.movement_timer.set_value(duration2);
            self.enemy.movement_duration = duration2;
            self.enemy.control.movement_easing = self.read_int(1);
            self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
        }
    }

    fn set_pos(&mut self) {
        let x = self.read_float(0);
        let y = self.read_float(1);
        self.enemy.position.x = x;
        self.enemy.position.y = y;
        self.enemy.position.z = 0.0;
        self.enemy.clamp_position();
    }

    fn set_anm_scripts(&mut self, idle_initial: i32, move_left: i32, move_right: i32, idle_left: i32, idle_right: i32, special: i32) {
        self.enemy.anm_scripts.idle_initial = idle_initial as i16;
        self.enemy.anm_scripts.move_left = move_left as i16;
        self.enemy.anm_scripts.move_right = move_right as i16;
        self.enemy.anm_scripts.idle_from_left = idle_left as i16;
        self.enemy.anm_scripts.idle_from_right = idle_right as i16;
        self.enemy.anm_scripts.special = special as i16;
        self.enemy.anm_direction = ENEMY_ANM_DIRECTION_UNSET;
    }

    fn apply_ecl_interpolation(&mut self) {
        let delta = self.read_float(1) - self.read_float(2);
        let value = delta * self.read_float(3) + self.read_float(2);
        self.write_float(0, value);
    }

    fn install_interpolation(&mut self) {
        let affected = self.raw_f32(0);
        let duration = self.read_int(1);
        let callback_index = self.read_int(2);
        let easing = self.read_int(3);
        let p0 = self.read_float(4);
        let p1 = self.read_float(5);
        let p2 = self.read_float(6);
        let p3 = self.read_float(7);
        for slot in &mut self.ctx.interpolation_slots {
            if slot.callback && slot.affected_variable != affected {
                continue;
            }
            slot.timer = Timer::new();
            slot.affected_variable = affected;
            slot.duration = duration;
            slot.callback_index = callback_index;
            slot.easing = easing;
            slot.callback = true;
            slot.parameters = [p0, p1, p2, p3];
            break;
        }
    }

    fn compare_branch(&mut self) -> bool {
        let result = match self.header.opcode {
            ECL_COMPARE_INT_EQUAL => self.read_int(0) == self.read_int(1),
            ECL_COMPARE_FLOAT_EQUAL => self.read_float(0) == self.read_float(1),
            ECL_COMPARE_INT_NOT_EQUAL => self.read_int(0) != self.read_int(1),
            ECL_COMPARE_FLOAT_NOT_EQUAL => self.read_float(0) != self.read_float(1),
            ECL_COMPARE_INT_LESS => self.read_int(0) < self.read_int(1),
            ECL_COMPARE_FLOAT_LESS => self.read_float(0) < self.read_float(1),
            ECL_COMPARE_INT_LESS_EQUAL => self.read_int(0) <= self.read_int(1),
            ECL_COMPARE_FLOAT_LESS_EQUAL => self.read_float(0) <= self.read_float(1),
            ECL_COMPARE_INT_GREATER => self.read_int(0) > self.read_int(1),
            ECL_COMPARE_FLOAT_GREATER => self.read_float(0) > self.read_float(1),
            ECL_COMPARE_INT_GREATER_EQUAL => self.read_int(0) >= self.read_int(1),
            ECL_COMPARE_FLOAT_GREATER_EQUAL => self.read_float(0) >= self.read_float(1),
            _ => false,
        };
        if result {
            let time = self.raw_i32(2);
            self.ctx.time.set_value(time);
            let disp = self.raw_i32(3);
            let next = self.ins_offset as i64 + i64::from(disp);
            self.ins = if next >= 0 { Some(next as usize) } else { None };
        }
        result
    }

    fn do_jump(&mut self) -> Flow {
        let time = self.raw_i32(0);
        self.ctx.time.set_value(time);
        let disp = self.raw_i32(1);
        let next = self.ins_offset as i64 + i64::from(disp);
        self.ins = if next >= 0 { Some(next as usize) } else { None };
        Flow::Redispatch
    }

    fn frame_tail(&mut self) {
        if self.enemy.life <= 0 {
            return;
        }
        let saved_position = self.enemy.position;
        let mut restore_position = false;
        if let Some(cb) = self.ctx.per_frame_callback {
            self.call_extended(i32::from(cb));
        }
        for i in 0..ENEMY_ECL_INTERPOLATION_SLOT_COUNT {
            if !self.ctx.interpolation_slots[i].callback {
                continue;
            }
            let mut duration;
            {
                let slot = &mut self.ctx.interpolation_slots[i];
                slot.timer.tick();
                duration = slot.duration;
                if duration != 0 && slot.timer.current >= duration {
                    slot.timer.set_value(duration);
                }
            }
            let slot_easing = self.ctx.interpolation_slots[i].easing;
            let timer_now = self.ctx.interpolation_slots[i].timer.current;
            let cb_index = self.ctx.interpolation_slots[i].callback_index;
            let params = self.ctx.interpolation_slots[i].parameters;
            let affected = self.ctx.interpolation_slots[i].affected_variable;
            let progress_raw = if duration != 0 {
                timer_now as f32 / duration as f32
            } else {
                0.0
            };
            let mut progress = progress_raw;
            match slot_easing {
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
            let value = if cb_index == 7 {
                let t0 = self.resolve_float(params[0]);
                let h1 = self.resolve_float(params[1]);
                let start_tangent = self.resolve_float(params[2]);
                let h3 = self.resolve_float(params[3]);
                let t = progress;
                let start_weight = (t - 1.0) * (t - 1.0) * (2.0 * t + 1.0);
                let target_weight = t * t * (3.0 - 2.0 * t);
                let w2 = (1.0 - t) * (1.0 - t) * t;
                let w3 = (t - 1.0) * t * t;
                start_weight * t0 + target_weight * h1 + w2 * start_tangent + w3 * h3
            } else {
                let start = self.resolve_float(params[0]);
                let end = self.resolve_float(params[1]);
                (end - start) * progress + start
            };
            let selector = affected as i32;
            if !self.write_float_selector(selector, value) {
                self.ctx.interpolation_slots[i].affected_variable = value;
            }
            if selector == ECL_ENEMY_POSITION_X
                || selector == ECL_ENEMY_POSITION_X + 1
                || selector == ECL_ENEMY_POSITION_X + 2
            {
                restore_position = true;
            }
            if duration != 0 && self.ctx.interpolation_slots[i].timer.current >= duration {
                self.ctx.interpolation_slots[i].callback = false;
            }
            let _ = &mut duration;
        }
        if restore_position {
            self.enemy.velocity.x = self.enemy.position.x - saved_position.x;
            self.enemy.velocity.y = self.enemy.position.y - saved_position.y;
            self.enemy.movement_angle =
                fmath::atan2_f(self.enemy.velocity.y, self.enemy.velocity.x);
            self.enemy.position = saved_position;
        }
    }

    fn call_extended(&mut self, index: i32) {
        match index {
            0 => {
                let pos = self.enemy.position;
                if let Some(anm) = self.world.enemies.enemy_anm {
                    let _ = anm;
                }
                self.world.spawn_death_effect_vms(pos);
                self.world.play_sound(0x12, 0);
                set_anm_game_speed(0.25);
            }
            1 => {
                let positions: Vec<Float3> = self
                    .world
                    .bullets
                    .bullets
                    .iter()
                    .filter(|b| b.state != crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE)
                    .filter(|b| b.vm.loaded_sprite.as_ref().map(|s| s.width).unwrap_or(0.0) >= PHOTO_BULLET_WIDTH_LARGE)
                    .map(|b| b.position)
                    .collect();
                for p in positions {
                    self.world.spawn_enemy(0, p, 1, 0, 0, false);
                }
            }
            2 => {
                let tag = self.ctx.script_state.extra_int_variables[2];
                let angle = self.ctx.script_state.extra_float_variables[2];
                let speed = self.ctx.script_state.extra_float_variables[3];
                self.reinitialize_owned_bullets(tag, angle, speed, 0x10, false, false, true);
                self.world.spell_background_interrupt(2, false);
                self.world.clear_color = 0;
            }
            3 => {
                let script = self
                    .world
                    .bullets
                    .bullet_anm;
                if let Some(loaded) = script {
                    for bullet in &mut self.world.bullets.bullets {
                        if bullet.state == crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE {
                            continue;
                        }
                        let script_base = PHOTO_BULLET_SCRIPT_BASES
                            .get(bullet.bullet_type.max(0) as usize)
                            .copied()
                            .unwrap_or(0);
                        let mut vm = std::mem::take(&mut bullet.vm);
                        self.world.anm.initialize_vm_ref(
                            &mut vm,
                            loaded,
                            script_base + i32::from(bullet.color),
                        );
                        vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
                        bullet.vm = vm;
                        let angle = bullet.angle;
                        let speed = bullet.speed;
                        bullet.velocity.from_angle_magnitude(angle, speed);
                        bullet.collidable = true;
                        bullet.capture_disabled = false;
                    }
                }
                self.world.spell_background_interrupt(3, false);
            }
            4 => {
                let tag = self.ctx.script_state.extra_int_variables[2];
                let angle = self.ctx.script_state.extra_float_variables[2];
                let speed = self.ctx.script_state.extra_float_variables[3];
                let bullet_anm = self.world.bullets.bullet_anm;
                let mut affected = Vec::new();
                for (i, bullet) in self.world.bullets.bullets.iter().enumerate() {
                    if bullet.state != crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE
                        && bullet.owner_tag == tag
                    {
                        affected.push(i);
                    }
                }
                if let Some(loaded) = bullet_anm {
                    for i in affected {
                        let bullet = &mut self.world.bullets.bullets[i];
                        let original_rotation = bullet.vm.rotation.z;
                        let script_base = PHOTO_BULLET_SCRIPT_BASES
                            .get(bullet.bullet_type.max(0) as usize)
                            .copied()
                            .unwrap_or(0);
                        let mut vm = std::mem::take(&mut bullet.vm);
                        self.world.anm.initialize_vm_ref(
                            &mut vm,
                            loaded,
                            script_base + 0x10 + i32::from(bullet.color),
                        );
                        vm.rotation.z = original_rotation;
                        vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
                        self.world.anm.execute_standalone_vm(&mut vm);
                        // FinalizeExtendedBulletAfterExecute: fade from full
                        // alpha to the dimmed captured-bullet alpha over 1 frame.
                        let mut timer = Timer::new();
                        timer.initialize();
                        vm.primary_alpha_interpolation.timer = timer;
                        vm.primary_alpha_interpolation.duration = 1;
                        vm.primary_alpha_interpolation.mode = 0;
                        vm.primary_alpha_interpolation.initial_tangent = 0;
                        vm.primary_alpha_interpolation.final_tangent = 0;
                        vm.primary_alpha_interpolation.initial = 0xff;
                        vm.primary_alpha_interpolation.final_value = 0x40;
                        let spd = if speed > PHOTO_BULLET_KEEP_SPEED {
                            speed
                        } else {
                            bullet.speed
                        };
                        bullet.velocity.from_angle_magnitude(angle + bullet.angle, spd);
                        bullet.vm = vm;
                        bullet.collidable = false;
                        bullet.capture_disabled = true;
                    }
                }
                self.world.spell_background_interrupt(2, false);
                self.world.clear_color = 0;
            }
            5 => {
                let tag = self.ctx.script_state.extra_int_variables[2];
                for bullet in &mut self.world.bullets.bullets {
                    if bullet.state == crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE
                        || bullet.owner_tag != tag
                        || !bullet.capture_disabled
                    {
                        continue;
                    }
                    let mut timer = Timer::new();
                    timer.initialize();
                    bullet.vm.primary_alpha_interpolation.timer = timer;
                    bullet.vm.primary_alpha_interpolation.duration = 30;
                    bullet.vm.primary_alpha_interpolation.mode = 0;
                    bullet.vm.primary_alpha_interpolation.initial_tangent = 0;
                    bullet.vm.primary_alpha_interpolation.final_tangent = 0;
                    bullet.vm.primary_alpha_interpolation.initial = 0x40;
                    bullet.vm.primary_alpha_interpolation.final_value = 0xff;
                }
            }
            6 => {
                let p = self.world.player.player_position;
                let e = &self.enemy.position;
                let dist_sq = (p.y - e.y) * (p.y - e.y) + (p.x - e.x) * (p.x - e.x);
                if dist_sq < 1024.0 {
                    self.world.player.movement_scale = 0.25;
                } else if dist_sq < 4096.0 {
                    self.world.player.movement_scale = (dist_sq - 1024.0) / 3072.0 * 0.75 + 0.25;
                }
                let handle = self.enemy.anm_handles[0];
                if let Some(vm) = self.world.anm.get_vm_mut(handle) {
                    vm.position_offset = photo_to_screen(self.enemy.position);
                }
            }
            7 => {
                let mut position = Float3::ZERO;
                position.from_angle_magnitude(self.enemy.movement_angle, 24.0);
                let handle0 = self.enemy.anm_handles[0];
                if let Some(vm) = self.world.anm.get_vm_mut(handle0) {
                    vm.position_offset = self.enemy.position.add(position);
                    vm.position_offset = photo_to_screen(vm.position_offset);
                    vm.position_offset.x -= PLAYFIELD_SCREEN_LEFT as f32;
                    vm.position_offset.y -= PLAYFIELD_SCREEN_TOP as f32;
                    vm.rotation.z = self.enemy.movement_angle;
                    position = vm.position_offset;
                }
                let handle1 = self.enemy.anm_handles[1];
                if let Some(vm) = self.world.anm.get_vm_mut(handle1) {
                    vm.position_offset = position;
                    vm.rotation.z = self.enemy.movement_angle;
                }
            }
            8 => {
                let script = self.ctx.script_state.extra_int_variables[2];
                let pos = self.enemy.world_position;
                let Some(loaded) = self.world.enemies.enemy_anm else {
                    return;
                };
                let vm_id = self.world.anm.create_vm_at_world(loaded, script, pos, 0);
                let sprite_index = self.enemy.vm.active_sprite_index;
                let enemy_flags = self.enemy.vm.flags;
                let enemy_rotation = self.enemy.vm.rotation;
                self.world.anm.set_vm_sprite_by_id(vm_id, i32::from(sprite_index));
                if let Some(vm) = self.world.anm.get_vm_mut(vm_id) {
                    vm.flags = (vm.flags & !(F_FLIP_X | F_FLIP_Y)) | (enemy_flags & (F_FLIP_X | F_FLIP_Y));
                    vm.rotation = enemy_rotation;
                }
            }
            9 => {
                let ints = self.ctx.script_state.int_variables;
                self.world.screen_effects.push(ScreenEffect::register(
                    ScreenEffectType::ShakeEnvelope,
                    ints[0],
                    ints[1],
                    ints[2],
                    ints[3],
                    0,
                ));
            }
            10 => self.spawn_script_laser(40),
            11 => {
                let v = self.ctx.script_state.float_variables[7];
                set_anm_game_speed(v);
            }
            12 => self.world.spell_background_interrupt(2, false),
            13 => {
                self.world.spell_background_interrupt(3, false);
                set_anm_game_speed(1.0);
            }
            14 => self.spawn_script_laser(300),
            15 => self.world.task.photo_sound_suppressed = true,
            16 => self.world.task.photo_sound_suppressed = false,
            17 => self.spawn_script_laser(120),
            18 => {
                self.world.task.photo_transition_active = true;
                self.world.spell_background_interrupt(2, true);
                self.world.play_sound(0x26, 0);
                set_anm_game_speed(1.0);
            }
            19 => {
                self.world.task.photo_transition_active = false;
                self.world.spell_background_interrupt(3, true);
                self.world.play_sound(0x0f, 0);
            }
            20 => self.run_photo_transition(),
            21 => {
                let tag = self.ctx.script_state.extra_int_variables[2];
                for bullet in &mut self.world.bullets.bullets {
                    if bullet.state == crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE
                        || bullet.owner_tag != tag
                    {
                        continue;
                    }
                    bullet.transform_flags = 0;
                    bullet.active_transform_flags = 0;
                    bullet.speed = 4.5;
                    bullet.velocity.from_angle_magnitude(bullet.angle, bullet.speed);
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn reinitialize_owned_bullets(
        &mut self,
        tag: i32,
        angle: f32,
        speed: f32,
        bank_offset: i32,
        _allow_capture: bool,
        _turn: bool,
        set_velocity: bool,
    ) {
        let Some(loaded) = self.world.bullets.bullet_anm else {
            return;
        };
        for bullet in &mut self.world.bullets.bullets {
            if bullet.state == crate::core::bullet::PHOTO_BULLET_STATE_INACTIVE
                || bullet.owner_tag != tag
            {
                continue;
            }
            let original = bullet.vm.rotation.z;
            let script_base = PHOTO_BULLET_SCRIPT_BASES
                .get(bullet.bullet_type.max(0) as usize)
                .copied()
                .unwrap_or(0);
            let mut vm = std::mem::take(&mut bullet.vm);
            self.world
                .anm
                .initialize_vm_ref(&mut vm, loaded, script_base + bank_offset + i32::from(bullet.color));
            vm.rotation.z = original;
            vm.pending_interrupt = PHOTO_BULLET_ANM_INTERRUPT_ACTIVATE;
            bullet.vm = vm;
            if set_velocity {
                bullet.velocity.from_angle_magnitude(angle, speed);
            }
            bullet.collidable = false;
            bullet.capture_disabled = true;
        }
    }

    fn spawn_script_laser(&mut self, sustain: i32) {
        let angle = self.ctx.script_state.extra_float_variables[2];
        let length = self.ctx.script_state.extra_float_variables[3];
        let script = self.ctx.script_state.extra_int_variables[2];
        let position = self.enemy.world_position.add(self.enemy.shoot_offset);
        let args = PhotoRotatingLaserSpawnArgs {
            position,
            angle,
            maximum_length: length,
            initial_length: length,
            maximum_width: 16.0,
            speed: 8.0,
            startup_duration: 1,
            growth_duration: 15,
            sustain_duration: sustain,
            fade_duration: 6,
            angular_velocity: 0.0,
            ..Default::default()
        };
        let id = self.world.spawn_rotating_laser(&args);
        if id == 0 {
            return;
        }
        if let Some(laser) = self
            .world
            .effects
            .effects
            .iter_mut()
            .rev()
            .find(|e| e.id == id)
        {
            if let Some(loaded) = self.world.enemies.enemy_anm {
                let mut vm = std::mem::take(&mut laser.body_vm);
                self.world.anm.initialize_vm_ref(&mut vm, loaded, script);
                laser.body_vm = vm;
            }
            laser.tail_vm.flags &= !F_DRAW_ENABLED;
        }
        let _ = BULLET_ANM_SCRIPT_LASER_TAIL_BASE;
    }

    fn run_photo_transition(&mut self) {
        let transition_frames = &mut self.ctx.script_state.extra_int_variables[2];
        if *transition_frames != 0 {
            *transition_frames -= 1;
            if *transition_frames == 60 {
                self.world.task.photo_transition_active = false;
                self.world.spell_background_interrupt(3, false);
                self.world.play_sound(0x0f, 0);
            }
        }
        if !self.world.task.photo_transition_active
            && *transition_frames == 0
            && self.world.player.camera.mode == PHOTO_CAMERA_CHARGING
            && self.world.camera_count_photo_targets() != 0
        {
            self.world.task.photo_transition_active = true;
            self.world.spell_background_interrupt(2, false);
            self.world.play_sound(0x26, 0);
            set_anm_game_speed(1.0);
            self.ctx.script_state.extra_int_variables[2] = 120;
            let cam = &self.world.player.camera;
            let goal_x = if cam.viewfinder_position.x < 0.0 {
                cam.viewfinder_size.x * 0.6 + cam.viewfinder_position.x
            } else {
                cam.viewfinder_position.x - cam.viewfinder_size.x * 0.6
            };
            let target_y = if self.world.player.player_position.y < self.enemy.position.y {
                self.world.anm.rng.next_f32() * 64.0 + self.enemy.position.y
            } else {
                self.enemy.position.y - self.world.anm.rng.next_f32() * 64.0
            };
            let target = Float3::new(goal_x, target_y, 0.0);
            let delta = target.sub(self.enemy.world_position);
            self.enemy.movement_interpolation_delta = delta;
            self.enemy.movement_interpolation_origin = self.enemy.position;
            self.enemy.movement_duration = 60;
            self.enemy.movement_timer.set_value(60);
            self.enemy.control.movement_easing = 4;
            self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_INTERPOLATED;
            self.enemy.velocity = Float3::ZERO;
        }
    }

    fn exec_opcode(&mut self) -> Flow {
        let opcode = self.header.opcode;
        match opcode {
            ECL_OPCODE_TERMINATE => return Flow::Terminate,
            ECL_OPCODE_SET_SECONDARY_TIME => {
                let v = self.read_int(0);
                self.ctx.secondary_time.set_value(v);
            }
            ECL_OPCODE_NOP => {}
            ECL_OPCODE_JUMP => return self.do_jump(),
            ECL_OPCODE_DECREMENT_AND_JUMP_IF_POSITIVE => {
                let cur = self.read_int(2);
                self.write_int(2, cur - 1);
                if self.read_int(2) <= 0 {
                    // advance
                } else {
                    return self.do_jump();
                }
            }
            ECL_OPCODE_SET_INT => {
                let v = self.read_int(1);
                self.write_int(0, v);
            }
            ECL_OPCODE_SET_FLOAT => {
                let v = self.read_float(1);
                self.write_float(0, v);
            }
            ECL_OPCODE_SET_INT_RANDOM_SIGN => {
                let sign = if self.world.anm.rng.next_u16() & 1 != 0 { 1 } else { -1 };
                let v = self.read_int(1) * sign;
                self.write_int(0, v);
            }
            ECL_OPCODE_SET_FLOAT_RANDOM_SIGN => {
                let sign = if self.world.anm.rng.next_u16() & 1 != 0 { 1.0 } else { -1.0 };
                let v = self.read_float(1) * sign;
                self.write_float(0, v);
            }
            ECL_OPCODE_INT_ADD_ASSIGN => {
                let cur = self.read_int(0);
                let rhs = self.read_int(1);
                self.write_int(0, cur.wrapping_add(rhs));
            }
            ECL_OPCODE_INT_SUBTRACT_ASSIGN => {
                let cur = self.read_int(0);
                let rhs = self.read_int(1);
                self.write_int(0, cur.wrapping_sub(rhs));
            }
            ECL_OPCODE_INT_MULTIPLY_ASSIGN => {
                let cur = self.read_int(0);
                let rhs = self.read_int(1);
                self.write_int(0, cur.wrapping_mul(rhs));
            }
            ECL_OPCODE_INT_DIVIDE_ASSIGN => {
                let cur = self.read_int(0);
                let rhs = self.read_int(1);
                self.write_int(0, if rhs != 0 { cur.wrapping_div(rhs) } else { 0 });
            }
            ECL_OPCODE_INT_REMAINDER_ASSIGN => {
                let cur = self.read_int(0);
                let rhs = self.read_int(1);
                self.write_int(0, if rhs != 0 { cur.wrapping_rem(rhs) } else { 0 });
            }
            ECL_OPCODE_FLOAT_ADD_ASSIGN => {
                let cur = self.read_float(0);
                let rhs = self.read_float(1);
                self.write_float(0, cur + rhs);
            }
            ECL_OPCODE_FLOAT_SUBTRACT_ASSIGN => {
                let cur = self.read_float(0);
                let rhs = self.read_float(1);
                self.write_float(0, cur - rhs);
            }
            ECL_OPCODE_FLOAT_MULTIPLY_ASSIGN => {
                let cur = self.read_float(0);
                let rhs = self.read_float(1);
                self.write_float(0, cur * rhs);
            }
            ECL_OPCODE_FLOAT_DIVIDE_ASSIGN => {
                let cur = self.read_float(0);
                let rhs = self.read_float(1);
                self.write_float(0, cur / rhs);
            }
            ECL_OPCODE_FLOAT_REMAINDER_ASSIGN => {
                let a = self.read_float(0);
                let b = self.read_float(1);
                self.write_float(0, fmath::fmod_f(a, b));
            }
            ECL_OPCODE_INT_ADD => {
                let a = self.read_int(1);
                let b = self.read_int(2);
                self.write_int(0, a.wrapping_add(b));
            }
            ECL_OPCODE_INT_SUBTRACT => {
                let a = self.read_int(1);
                let b = self.read_int(2);
                self.write_int(0, a.wrapping_sub(b));
            }
            ECL_OPCODE_INT_MULTIPLY => {
                let a = self.read_int(1);
                let b = self.read_int(2);
                self.write_int(0, a.wrapping_mul(b));
            }
            ECL_OPCODE_INT_DIVIDE => {
                let a = self.read_int(1);
                let b = self.read_int(2);
                self.write_int(0, if b != 0 { a.wrapping_div(b) } else { 0 });
            }
            ECL_OPCODE_INT_REMAINDER => {
                let a = self.read_int(1);
                let b = self.read_int(2);
                self.write_int(0, if b != 0 { a.wrapping_rem(b) } else { 0 });
            }
            ECL_OPCODE_FLOAT_ADD => {
                let a = self.read_float(1);
                let b = self.read_float(2);
                self.write_float(0, a + b);
            }
            ECL_OPCODE_FLOAT_SUBTRACT => {
                let a = self.read_float(1);
                let b = self.read_float(2);
                self.write_float(0, a - b);
            }
            ECL_OPCODE_FLOAT_MULTIPLY => {
                let a = self.read_float(1);
                let b = self.read_float(2);
                self.write_float(0, a * b);
            }
            ECL_OPCODE_FLOAT_DIVIDE => {
                let a = self.read_float(1);
                let b = self.read_float(2);
                self.write_float(0, a / b);
            }
            ECL_OPCODE_FLOAT_REMAINDER => {
                let a = self.read_float(1);
                let b = self.read_float(2);
                self.write_float(0, fmath::fmod_f(a, b));
            }
            ECL_OPCODE_INT_INCREMENT => {
                let cur = self.read_int(0);
                self.write_int(0, cur.wrapping_add(1));
            }
            ECL_OPCODE_INT_DECREMENT => {
                let cur = self.read_int(0);
                self.write_int(0, cur.wrapping_sub(1));
            }
            ECL_OPCODE_FLOAT_SINE => {
                let v = self.read_float(1);
                self.write_float(0, fmath::sin_f(v));
            }
            ECL_OPCODE_FLOAT_COSINE => {
                let v = self.read_float(1);
                self.write_float(0, fmath::cos_f(v));
            }
            ECL_OPCODE_POINT_ANGLE => {
                let y2 = self.read_float(4);
                let x2 = self.read_float(3);
                let y1 = self.read_float(2);
                let x1 = self.read_float(1);
                self.write_float(0, fmath::atan2_f(y2 - y1, x2 - x1));
            }
            ECL_OPCODE_INTERPOLATE_VALUE => self.apply_ecl_interpolation(),
            ECL_OPCODE_INSTALL_INTERPOLATION => self.install_interpolation(),
            ECL_OPCODE_NORMALIZE_ANGLE => {
                let v = self.read_float(0);
                self.write_float(0, fmath::add_normalize_angle(v, 0.0));
            }
            ECL_OPCODE_POLAR_TO_CARTESIAN => {
                let angle = fmath::add_normalize_angle(self.read_float(2), 0.0);
                let magnitude = self.read_float(3);
                let x = fmath::cos_f(angle) * magnitude;
                let y = fmath::sin_f(angle) * magnitude;
                self.write_float(0, x);
                self.write_float(1, y);
            }
            ECL_OPCODE_POINT_DISTANCE => {
                let dy = self.read_float(1) - self.read_float(3);
                let dx = self.read_float(2) - self.read_float(4);
                self.write_float(0, fmath::sqrt_f(dx * dx + dy * dy));
            }
            ECL_COMPARE_INT_EQUAL..=ECL_COMPARE_FLOAT_GREATER_EQUAL => {
                if self.compare_branch() {
                    return Flow::Redispatch;
                }
            }
            ECL_OPCODE_CALL => {
                let raw_sub = self.raw_i32(0);
                let ret = self.ins.and_then(|off| self.advance_from(off));
                self.ctx.current_instr = ret;
                let suppress = self.enemy.control.suppress_ecl_call_stack;
                if !suppress {
                    let idx = self.depth.max(0) as usize;
                    if idx < ENEMY_ECL_CALL_STACK_DEPTH {
                        while self.stack.len() <= idx {
                            self.stack.push(EnemyEclContext::default());
                        }
                        self.stack[idx] = self.ctx.clone();
                    }
                }
                self.initialize_active_ctx(raw_sub as i16);
                self.ctx.script_state.call_parameters = self.world.enemies.call_parameters;
                if !suppress && self.depth < ENEMY_ECL_CALL_STACK_DEPTH as i16 - 1 {
                    self.depth += 1;
                }
                return Flow::Restart;
            }
            ECL_OPCODE_RETURN => {
                self.depth -= 1;
                if self.depth < 0 {
                    let index = self.ctx.child_context_slot - 1;
                    if index >= 0 {
                        if let Some(slot) = self.enemy.child_ecl_blocks.get_mut(index as usize) {
                            *slot = None;
                        }
                    }
                    self.load_main();
                    return Flow::RetireChild;
                }
                let d = self.depth as usize;
                if let Some(saved) = self.stack.get(d).cloned() {
                    self.ctx = saved;
                }
                return Flow::Restart;
            }
            ECL_OPCODE_PLAY_PRIMARY_ANM => {
                let script = self.read_int(0);
                if let Some(loaded) = self.world.enemies.enemy_anm {
                    let vm = &mut self.enemy.vm;
                    self.world.anm.start_loaded_script_ref(vm, loaded, script);
                }
                self.enemy.control.alternate_anm_bank = false;
            }
            ECL_OPCODE_SET_PRIMARY_ANM_SEQUENCE => {
                let base = self.read_int(0);
                self.set_anm_scripts(base, base + 1, base + 2, base + 3, base + 4, base + 5);
                self.enemy.control.alternate_anm_bank = false;
            }
            ECL_OPCODE_SET_PRIMARY_ANM_SCRIPTS => {
                let a = self.read_int(0);
                let b = self.read_int(1);
                let c = self.read_int(2);
                let d = self.read_int(3);
                let e = self.read_int(4);
                let f = self.read_int(5);
                self.set_anm_scripts(a, b, c, d, e, f);
                self.enemy.control.alternate_anm_bank = false;
            }
            ECL_OPCODE_PLAY_ALTERNATE_ANM => {
                let script = self.read_int(0);
                if let Some(loaded) = self.world.enemies.alternate_enemy_anm {
                    let vm = &mut self.enemy.vm;
                    self.world.anm.start_loaded_script_ref(vm, loaded, script);
                }
                self.enemy.control.alternate_anm_bank = true;
            }
            ECL_OPCODE_SET_ALTERNATE_ANM_SEQUENCE => {
                let base = self.read_int(0);
                self.set_anm_scripts(base, base + 1, base + 2, base + 3, base + 4, base + 5);
                self.enemy.control.alternate_anm_bank = true;
            }
            ECL_OPCODE_SET_ALTERNATE_ANM_SCRIPTS => {
                let a = self.read_int(0);
                let b = self.read_int(1);
                let c = self.read_int(2);
                let d = self.read_int(3);
                let e = self.read_int(4);
                let f = self.read_int(5);
                self.set_anm_scripts(a, b, c, d, e, f);
                self.enemy.control.alternate_anm_bank = true;
            }
            ECL_OPCODE_PLAY_SPECIAL_ANM => {
                let script = i32::from(self.enemy.anm_scripts.special);
                let loaded = if !self.enemy.control.alternate_anm_bank {
                    self.world.enemies.enemy_anm
                } else {
                    self.world.enemies.alternate_enemy_anm
                };
                if let Some(loaded) = loaded {
                    let vm = &mut self.enemy.vm;
                    self.world.anm.start_loaded_script_ref(vm, loaded, script);
                }
            }
            ECL_OPCODE_SET_POSITION => self.set_pos(),
            ECL_OPCODE_INTERPOLATE_TO_WORLD_POINT => self.configure_relative_motion(),
            ECL_OPCODE_SET_POLAR_MOTION => {
                let angle = self.read_float(0);
                self.enemy.movement_angle = fmath::add_normalize_angle(angle, 0.0);
                self.enemy.speed = self.read_float(1);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
                self.enemy.movement_duration = 0;
                self.enemy.movement_timer.set_value(0);
            }
            ECL_OPCODE_MOVE_IN_DIRECTION => {
                if self.read_int(0) <= 0 {
                    let angle = self.read_float(2);
                    self.enemy.movement_angle = fmath::add_normalize_angle(angle, 0.0);
                    self.enemy.speed = self.read_float(3);
                    self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
                    self.enemy.movement_duration = 0;
                    self.enemy.movement_timer.set_value(0);
                } else {
                    self.configure_polar_motion();
                }
            }
            ECL_OPCODE_MOVE_WITH_BOUNDARY_BIASED_ANGLE => self.begin_boundary_aware_move(),
            ECL_OPCODE_SET_AIMED_ANGLE_AND_SPEED => {
                let base = self.read_float(0);
                let angle = self.world.player.angle_from_point(self.enemy.position);
                self.enemy.movement_angle = fmath::add_normalize_angle(base, angle);
                self.enemy.speed = self.read_float(1);
            }
            ECL_OPCODE_MOVE_IN_DIRECTION_AIM_IF_UNTIMED => {
                if self.read_int(0) <= 0 {
                    let base = self.read_float(2);
                    let angle = self.world.player.angle_from_point(self.enemy.position);
                    self.enemy.movement_angle = fmath::add_normalize_angle(base, angle);
                    self.enemy.speed = self.read_float(3);
                    self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
                    let duration = self.read_int(0);
                    self.enemy.movement_duration = duration;
                    self.enemy.movement_timer.set_value(duration);
                } else {
                    self.configure_polar_motion();
                }
            }
            ECL_OPCODE_SET_ANGULAR_VELOCITY => {
                self.enemy.angular_velocity = self.read_float(0);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
            }
            ECL_OPCODE_SET_ACCELERATION => {
                self.enemy.acceleration = self.read_float(0);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_POLAR;
            }
            ECL_OPCODE_ORBIT_AROUND_POINT => {
                let duration = self.read_int(0);
                self.enemy.movement_duration = duration;
                self.enemy.movement_timer.set_value(duration);
                self.enemy.movement_interpolation_origin.x = self.read_float(1);
                self.enemy.movement_interpolation_origin.y = self.read_float(2);
                self.enemy.orbit_angle = self.read_float(3);
                self.enemy.orbit_angular_velocity = self.read_float(4);
                self.enemy.orbit_radius = self.read_float(5);
                self.enemy.radial_velocity = self.read_float(6);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_ORBIT;
            }
            ECL_OPCODE_ORBIT_AROUND_CURRENT_POSITION => {
                let duration = self.read_int(0);
                self.enemy.movement_duration = duration;
                self.enemy.movement_timer.set_value(duration);
                self.enemy.movement_interpolation_origin = self.enemy.position;
                self.enemy.orbit_angle = self.read_float(1);
                self.enemy.orbit_angular_velocity = self.read_float(2);
                self.enemy.orbit_radius = 0.0;
                self.enemy.radial_velocity = self.read_float(3);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_ORBIT;
            }
            ECL_OPCODE_UPDATE_ORBIT_VELOCITIES => {
                let duration = self.read_int(0);
                self.enemy.movement_duration = duration;
                self.enemy.movement_timer.set_value(duration);
                self.enemy.orbit_angular_velocity = self.read_float(1);
                self.enemy.radial_velocity = self.read_float(2);
                self.enemy.control.movement_mode = PHOTO_ENEMY_MOVEMENT_ORBIT;
            }
            ECL_OPCODE_SET_MOVEMENT_BOUNDS => {
                self.enemy.movement_bounds.lower.x = self.read_float(0);
                self.enemy.movement_bounds.lower.y = self.read_float(1);
                self.enemy.movement_bounds.upper.x = self.read_float(2);
                self.enemy.movement_bounds.upper.y = self.read_float(3);
                self.enemy.control.clamp_to_movement_bounds = true;
            }
            ECL_OPCODE_DISABLE_MOVEMENT_BOUNDS => {
                self.enemy.control.clamp_to_movement_bounds = false;
            }
            ECL_OPCODE_SET_HITBOX_XY => {
                self.enemy.collision_size.x = self.read_float(0);
                self.enemy.collision_size.y = self.read_float(1);
            }
            ECL_OPCODE_SET_SECONDARY_XY_SIZE => {
                self.enemy.secondary_hitbox_dimensions.x = self.read_float(0);
                self.enemy.secondary_hitbox_dimensions.y = self.read_float(1);
            }
            ECL_OPCODE_SET_INTERACTION_FLAGS => {
                let lhs = self.read_int(0);
                self.enemy.control.unknown_006 = lhs & 1 == 0;
                self.enemy.control.collidable = lhs & 2 == 0;
                self.enemy.control.unknown_003 = lhs & 4 == 0;
                self.enemy.control.hidden_from_draw_groups = lhs & 8 != 0;
                self.enemy.control.skip_offscreen_check = lhs & 0x10 != 0;
                self.enemy.secondary_control.unknown_003 = lhs & 0x20 != 0;
            }
            ECL_OPCODE_APPLY_INTERACTION_MASK => {
                let lhs = self.read_int(0);
                if lhs & 1 != 0 {
                    self.enemy.control.unknown_006 = false;
                }
                if lhs & 2 != 0 {
                    self.enemy.control.collidable = false;
                }
                if lhs & 4 != 0 {
                    self.enemy.control.unknown_003 = false;
                }
                if lhs & 8 != 0 {
                    self.enemy.control.hidden_from_draw_groups = true;
                }
                if lhs & 0x10 != 0 {
                    self.enemy.control.skip_offscreen_check = true;
                }
                if lhs & 0x20 != 0 {
                    self.enemy.secondary_control.unknown_003 = true;
                }
            }
            ECL_OPCODE_CLEAR_INTERACTION_MASK => {
                let lhs = self.read_int(0);
                if lhs & 1 != 0 {
                    self.enemy.control.unknown_006 = true;
                }
                if lhs & 2 != 0 {
                    self.enemy.control.collidable = true;
                }
                if lhs & 4 != 0 {
                    self.enemy.control.unknown_003 = true;
                }
                if lhs & 8 != 0 {
                    self.enemy.control.hidden_from_draw_groups = false;
                }
                if lhs & 0x10 != 0 {
                    self.enemy.control.skip_offscreen_check = false;
                }
                if lhs & 0x20 != 0 {
                    self.enemy.secondary_control.unknown_003 = false;
                }
            }
            ECL_OPCODE_SET_MINIMUM_SHOT_DISTANCE => {
                let v = self.read_float(0);
                self.enemy.minimum_player_distance_squared = v * v;
            }
            ECL_OPCODE_SPAWN_ENEMY_AT_SELF => {
                if self.enemy.life > 0 {
                    let sub = self.raw_i32(0);
                    let pos = self.enemy.position;
                    let state = self.ctx.script_state;
                    self.world.spawn_enemy_with_context(sub, pos, ECL_SPAWNED_ENEMY_LIFE, 0, 0, state);
                }
            }
            ECL_OPCODE_SPAWN_ENEMY_AT_OFFSET => {
                if self.enemy.life > 0 {
                    let packet = self.raw_operand_bytes(self.ins_offset + 12, 16);
                    if packet.len() == 16 {
                        let sub = i32::from_le_bytes(packet[0..4].try_into().unwrap_or([0; 4]));
                        let mut ox = f32::from_le_bytes(packet[4..8].try_into().unwrap_or([0; 4]));
                        let mut oy = f32::from_le_bytes(packet[8..12].try_into().unwrap_or([0; 4]));
                        let mut oz = f32::from_le_bytes(packet[12..16].try_into().unwrap_or([0; 4]));
                        if self.header.operand_flags & 2 != 0 {
                            ox = self.resolve_float(ox);
                        }
                        if self.header.operand_flags & 4 != 0 {
                            oy = self.resolve_float(oy);
                        }
                        if self.header.operand_flags & 8 != 0 {
                            oz = self.resolve_float(oz);
                        }
                        let pos = self.enemy.position.add(Float3::new(ox, oy, oz));
                        let state = self.ctx.script_state;
                        self.world.spawn_enemy_with_context(sub, pos, ECL_SPAWNED_ENEMY_LIFE, 0, 0, state);
                    }
                }
            }
            ECL_OPCODE_RESET_NON_PHOTO_TARGETS => {
                self.world.reset_non_photo_targets();
            }
            ECL_OPCODE_SHOOT_FAN_AIMED..=ECL_OPCODE_SHOOT_RANDOM => {
                if self.enemy.life <= 0 {
                    // skip
                } else if self.enemy.control.defer_shot_instruction {
                    if self.current_header().is_some()
                        && let Some(file) = self.world.enemies.ecl_file.as_ref()
                        && let Some(shot) = EclShotInstruction::parse(file, self.ins_offset)
                    {
                        self.enemy.pending_shot_instruction = shot;
                    }
                } else {
                    self.dispatch_shot_from(self.ins_offset + 12, self.header.operand_flags);
                }
            }
            ECL_OPCODE_SET_BULLET_TRANSFORM => {
                let slot = self.read_int(0);
                let kind = self.read_int(1);
                let allow = self.read_int(2);
                let i2 = self.read_int(3);
                let i3 = self.read_int(4);
                let f0 = self.read_float(5);
                let f1 = self.read_float(6);
                if let Some(tr) = self.enemy.bullet_spawn_descriptor.transforms.get_mut(slot.max(0) as usize) {
                    tr.kind = kind as u32;
                    tr.allow_while_active = allow;
                    tr.payload = crate::core::bullet::TransformPayload::from_f32_f32_i32_i32(f0, f1, i2, i3);
                }
            }
            ECL_OPCODE_SET_SHOT_INTERVAL => {
                self.enemy.shoot_interval_frames = self.read_int(0);
                if self.enemy.shoot_interval_frames != 0 {
                    self.enemy.shoot_interval_timer = Timer::new();
                }
            }
            ECL_OPCODE_SET_SHOT_INTERVAL_RANDOM_PHASE => {
                self.enemy.shoot_interval_frames = self.read_int(0);
                if self.enemy.shoot_interval_frames != 0 {
                    let r = self.world.anm.rng.next_u32_in_range(self.enemy.shoot_interval_frames as u32) as i32;
                    self.enemy.shoot_interval_timer.set_value(r);
                }
            }
            ECL_OPCODE_ENABLE_SHOT_DEFERRAL => self.enemy.control.defer_shot_instruction = true,
            ECL_OPCODE_DISABLE_SHOT_DEFERRAL => self.enemy.control.defer_shot_instruction = false,
            ECL_OPCODE_SPAWN_PREPARED_BULLET_PATTERN => {
                let pos = self.enemy.position.add(self.enemy.shoot_offset);
                self.enemy.bullet_spawn_descriptor.position = pos;
                let desc = self.enemy.bullet_spawn_descriptor.clone();
                self.world.spawn_bullet_pattern(&desc);
            }
            ECL_OPCODE_SET_SHOT_OFFSET_XY => {
                self.enemy.shoot_offset.x = self.read_float(0);
                self.enemy.shoot_offset.y = self.read_float(1);
                self.enemy.shoot_offset.z = 0.0;
            }
            ECL_OPCODE_SET_PHOTO_TARGET_SLOT => {
                let slot = self.read_int(0);
                if slot >= 0 && (slot as usize) < self.world.enemies.photo_targets.len() {
                    let idx = self.enemy.enemy_index.max(0) as usize;
                    self.world.enemies.photo_targets[slot as usize] = Some(idx);
                    self.enemy.control.photo_target = true;
                    self.enemy.photo_target_slot = slot as u8;
                } else if (self.enemy.photo_target_slot as usize) < self.world.enemies.photo_targets.len() {
                    self.world.enemies.photo_targets[self.enemy.photo_target_slot as usize] = None;
                    self.enemy.control.photo_target = false;
                }
            }
            ECL_OPCODE_SET_ENEMY_DRAW_GROUP => {
                self.enemy.draw_group = self.read_int(0) as u8;
            }
            ECL_OPCODE_PLAY_POSITIONED_SOUND => {
                let idx = self.read_int(0);
                let x = self.enemy.position.x;
                self.world.play_sound_positioned(idx, x);
            }
            ECL_OPCODE_SET_BULLET_PATTERN_SOUNDS => {
                let sound0 = self.read_int(0);
                if sound0 >= 0 {
                    let spawn_sound = self.read_int(0);
                    self.enemy.bullet_spawn_descriptor.spawn_sound = spawn_sound;
                    self.enemy.bullet_spawn_descriptor.transform_flags |=
                        PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND;
                } else {
                    self.enemy.bullet_spawn_descriptor.transform_flags &=
                        !PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND;
                }
                self.enemy.bullet_spawn_descriptor.transform_sound = self.read_int(1);
            }
            ECL_OPCODE_SET_CAPTURE_SUBROUTINE => {
                self.enemy.photo_capture_ecl_subroutine_id = self.raw_bits(0) as u16 as i16;
            }
            ECL_OPCODE_SET_SUBROUTINE_SLOT => {
                let value = self.read_int(0) as i16;
                let slot = self.read_int(1);
                if slot >= 0 && (slot as usize) < self.enemy.ecl_subroutine_ids.len() {
                    self.enemy.ecl_subroutine_ids[slot as usize] = value;
                }
            }
            ECL_OPCODE_CALL_REGISTERED_SUBROUTINE => {
                let sub = self.read_int(0) as i16;
                self.enemy.pending_ecl_subroutine_index = sub;
                self.enter_registered_subroutine();
                return Flow::Restart;
            }
            ECL_OPCODE_SET_ALL_LIFE_VALUES => {
                let v = self.read_int(0);
                self.enemy.phase_starting_life = v;
                self.enemy.life = v;
                self.enemy.maximum_life = v;
            }
            ECL_OPCODE_SET_COMPLETION_COUNTDOWN => {
                let v = self.read_int(0);
                self.world.task.completion_timer.set_value(v);
                self.world.task.completion_hud_enabled = v != 0;
            }
            ECL_OPCODE_SCHEDULE_CALL_AT_PHOTO_INDEX => {
                let slot1 = self.read_int(0);
                let photo_index = self.read_int(1);
                let slot2 = self.read_int(0);
                let sub = self.read_int(2);
                for slot in [slot1, slot2] {
                    if slot >= 0 && (slot as usize) < self.enemy.ecl_schedule.photo_indices.len() {
                        if slot == slot1 {
                            // first store happens before the second slot read
                        }
                    }
                }
                if slot1 >= 0 && (slot1 as usize) < self.enemy.ecl_schedule.photo_indices.len() {
                    self.enemy.ecl_schedule.photo_indices[slot1 as usize] = photo_index;
                }
                if slot2 >= 0 && (slot2 as usize) < self.enemy.ecl_schedule.subroutine_words.len() {
                    self.enemy.ecl_schedule.subroutine_words[slot2 as usize] = sub;
                }
            }
            ECL_OPCODE_STORE_PAIR_AND_RESET_ECL_TIMER => {
                self.enemy.ecl_timer_reset_words.first = self.read_int(0);
                self.enemy.ecl_timer_reset_words.second = self.read_int(1);
                self.enemy.ecl_timer = Timer::new();
            }
            ECL_OPCODE_REPLACE_CHILD_CONTEXT => {
                let lhs = self.read_int(0);
                if lhs >= 0 && (lhs as usize) < self.enemy.child_ecl_blocks.len() {
                    self.enemy.child_ecl_blocks[lhs as usize] = None;
                    let sub = self.read_int(1);
                    if sub >= 0 {
                        let sub2 = self.read_int(1);
                        let mut block = EnemyChildEclBlock::default();
                        block.sub_id = sub2;
                        Self::initialize_ctx_for_world(self.world, &mut block.ecl_context, sub2 as i16);
                        block.ecl_context.script_state = self.ctx.script_state;
                        self.enemy.child_ecl_blocks[lhs as usize] = Some(block);
                    }
                }
            }
            ECL_OPCODE_SET_ENEMY_CONTROL_BIT_23 => {
                self.enemy.control.unknown_023 = (self.raw_bits(0) & 0xff) as u8;
            }
            ECL_OPCODE_CALL_EXTENDED_CALLBACK => {
                let idx = self.read_int(0);
                self.call_extended(idx);
            }
            ECL_OPCODE_SET_PER_FRAME_CALLBACK => {
                let idx = self.read_int(0);
                if idx >= 0 {
                    self.ctx.per_frame_callback = Some(idx as u8);
                    self.ctx.per_frame_instruction = Some(self.ins_offset);
                } else {
                    self.ctx.per_frame_callback = None;
                }
            }
            ECL_OPCODE_ADD_SCRIPT_TIME => {
                let v = self.read_int(0);
                self.ctx.time.add(v as f32);
            }
            ECL_OPCODE_QUEUE_ENEMY_VM_INTERRUPT => {
                let v = self.read_int(0) as i16;
                self.enemy.vm.pending_interrupt = v;
            }
            ECL_OPCODE_SET_CALL_STACK_SUPPRESSION => {
                self.enemy.control.suppress_ecl_call_stack = (self.raw_bits(0) & 0xff) != 0;
            }
            ECL_OPCODE_COPY_CAPTURE_ID_AND_RESET_ECL_TIMER => {
                self.enemy.ecl_timer_reset_words.second =
                    i32::from(self.enemy.photo_capture_ecl_subroutine_id);
                self.enemy.ecl_timer = Timer::new();
            }
            ECL_OPCODE_SET_DRAW_GROUP_2_AND_CONTROL_BIT_7 => {
                self.enemy.control.unknown_007 = (self.raw_bits(0) & 0xff) != 0;
                self.enemy.draw_group = 2;
            }
            ECL_OPCODE_CONFIGURE_ENEMY_TRAIL => {
                let _flags = self.raw_i32(0) as u8;
                let _len = self.read_int(1) as i16;
                let _u4 = self.read_int(2) as i16;
                let _stride = self.read_int(3) as i16;
            }
            ECL_OPCODE_SET_ENEMY_TIMER_4CAC => {
                let v = self.read_int(0);
                self.enemy.timer_4cac.set_value(v);
            }
            ECL_OPCODE_SET_ENEMY_VM_ROTATION_Z => {
                self.enemy.vm.rotation.z = self.read_float(0);
            }
            ECL_OPCODE_POLAR_TO_CARTESIAN_Y_THEN_X => {
                let a = self.read_float(2);
                let m = self.read_float(3);
                self.write_float(1, fmath::sin_f(a) * m);
                let a2 = self.read_float(2);
                let m2 = self.read_float(3);
                self.write_float(0, fmath::cos_f(a2) * m2);
            }
            ECL_OPCODE_RANDOM_ANGLE_BY_HORIZONTAL_REGION => {
                let cond = (self.world.player.player_position.x < self.enemy.position.x
                    && self.enemy.position.x > ECL_ANGLE_REGION_LEFT_X)
                    || self.enemy.position.x > ECL_ANGLE_REGION_RIGHT_X;
                let value = if cond {
                    fmath::add_normalize_angle(
                        self.world.anm.rng.next_f32() * fmath::PI / 2.0 + fmath::PI * 0.75,
                        0.0,
                    )
                } else {
                    self.world.anm.rng.next_f32() * fmath::PI / 2.0 - fmath::PI * 0.25
                };
                self.write_float(0, value);
            }
            ECL_OPCODE_SET_ENEMY_CONTROL_BIT_28 => {
                self.enemy.control.unknown_028 = self.read_int(0) as u8;
            }
            ECL_OPCODE_SET_PHASE_STARTING_LIFE => {
                self.enemy.phase_starting_life = self.read_int(0);
            }
            ECL_OPCODE_SET_SECONDARY_CONTROL_BIT_5 => {
                self.enemy.secondary_control.unknown_005 = self.read_int(0);
            }
            ECL_OPCODE_SET_PHOTO_LIMIT => {
                self.world.player.camera.photo_limit = self.read_int(0);
            }
            ECL_OPCODE_SIGNAL_PLAYER_DEATH_TRANSITION_COMPLETE => {
                self.world.task.player_death_transition_complete = true;
            }
            ECL_OPCODE_SET_PHOTO_MARKER_PULSE => {
                self.enemy.secondary_control.show_photo_marker = self.read_int(0) != 0;
                let v = self.read_int(1);
                self.enemy.photo_marker_pulse_timer.set_value(v);
            }
            ECL_OPCODE_DESPAWN_BULLETS_AND_LASERS => {
                self.world.despawn_all_bullets_and_lasers();
            }
            ECL_OPCODE_BEGIN_PHOTO_CARD_SESSION => {
                let text = self.raw_operand_bytes(self.ins_offset + 12, 0x30);
                let pos = self.enemy.position;
                self.world.begin_photo_card(&text, pos);
            }
            ECL_OPCODE_FINISH_PHOTO_CARD_SESSION => {
                let attached = self.enemy.attached_vm_id;
                self.world.finish_photo_card(attached);
                self.enemy.attached_vm_id = 0;
            }
            ECL_OPCODE_SPAWN_PHOTO_PULSE => {
                let v = self.read_int(0);
                self.enemy.photo_pulse_timer.set_value(v);
                self.enemy.photo_pulse_duration_timer.set_value(v);
                let pos = self.enemy.position;
                self.enemy.photo_pulse_vm_id = self.world.spawn_photo_pulse(pos);
                self.world.play_sound(0x2d, 0);
            }
            ECL_OPCODE_SPAWN_STRAIGHT_LASER
            | ECL_OPCODE_SPAWN_STRAIGHT_LASER_AIMED => {
                let aimed = opcode == ECL_OPCODE_SPAWN_STRAIGHT_LASER_AIMED;
                let laser_type = self.read_int(0) as i16;
                let color = self.read_int(1) as i16;
                let speed = self.read_float(2);
                let raw_angle = self.read_float(3);
                let maximum_length = self.read_float(4);
                let width = self.read_float(5);
                let position = self.enemy.world_position.add(self.enemy.shoot_offset);
                let angle = if aimed {
                    fmath::add_normalize_angle(
                        raw_angle,
                        self.world.player.angle_from_point(position),
                    )
                } else {
                    fmath::add_normalize_angle(raw_angle, 0.0)
                };
                let args = PhotoStraightLaserSpawnArgs {
                    position,
                    angle,
                    maximum_length,
                    initial_length: 0.0,
                    width,
                    speed,
                    laser_type,
                    color,
                    ..Default::default()
                };
                self.world.spawn_straight_laser(&args);
            }
            ECL_OPCODE_SPAWN_ROTATING_LASER
            | ECL_OPCODE_SPAWN_ROTATING_LASER_AIMED
            | ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER
            | ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER_AIMED
            | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER
            | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_AIMED
            | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_FAST_EXTENSION => {
                let aimed = matches!(
                    opcode,
                    ECL_OPCODE_SPAWN_ROTATING_LASER_AIMED
                        | ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER_AIMED
                        | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_AIMED
                );
                let extending = matches!(
                    opcode,
                    ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER
                        | ECL_OPCODE_SPAWN_EXTENDING_ROTATING_LASER_AIMED
                );
                let moving = matches!(
                    opcode,
                    ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER
                        | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_AIMED
                        | ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_FAST_EXTENSION
                );
                let laser_type = self.read_int(0) as i16;
                let color = self.read_int(1) as i16;
                let raw_angle = self.read_float(2);
                let maximum_length = self.read_float(3);
                let maximum_width = self.read_float(4);
                let startup_duration = self.read_int(5);
                let growth_duration = self.read_int(6);
                let sustain_duration = self.read_int(7);
                let fade_duration = self.read_int(8);
                let raw_angular = self.read_float(9);
                let follow = self.raw_i32(10) != 0;
                let position = self.enemy.world_position.add(self.enemy.shoot_offset);
                let angle = if aimed {
                    fmath::add_normalize_angle(
                        raw_angle,
                        self.world.player.angle_from_point(position),
                    )
                } else {
                    fmath::add_normalize_angle(raw_angle, 0.0)
                };
                let initial_length = if extending { 0.0 } else { maximum_length };
                let mut velocity = Float3::ZERO;
                let mut speed = PHOTO_LASER_DEFAULT_SPEED;
                if moving {
                    velocity.x = self.read_float(11);
                    velocity.y = self.read_float(12);
                    speed = if opcode == ECL_OPCODE_SPAWN_MOVING_ROTATING_LASER_FAST_EXTENSION {
                        5.0
                    } else {
                        2.0
                    };
                }
                let args = PhotoRotatingLaserSpawnArgs {
                    position,
                    velocity,
                    angle,
                    angular_velocity: fmath::add_normalize_angle(raw_angular, 0.0),
                    maximum_length,
                    initial_length,
                    maximum_width,
                    speed,
                    startup_duration,
                    growth_duration,
                    sustain_duration,
                    fade_duration,
                    laser_type,
                    color,
                    flags: u32::from(follow),
                };
                self.world.spawn_rotating_laser(&args);
            }
            ECL_OPCODE_SET_PHOTO_SCORE_MULTIPLIER => {
                self.world.stage.score_multiplier = self.read_float(0);
            }
            ECL_OPCODE_SPAWN_ENEMY_VM_AT_WORLD => {
                let script = self.read_int(0);
                let pos = self.enemy.world_position.add(self.enemy.shoot_offset);
                self.world.spawn_enemy_anm_at_world(script, pos);
            }
            ECL_OPCODE_STORE_ENEMY_WORLD_VM_HANDLE => {
                let handle_idx = self.read_int(0);
                let script = self.read_int(1);
                let pos = self.enemy.world_position.add(self.enemy.shoot_offset);
                let id = self.world.spawn_enemy_anm_at_world(script, pos);
                if handle_idx >= 0 && (handle_idx as usize) < self.enemy.anm_handles.len() {
                    self.enemy.anm_handles[handle_idx as usize] = id;
                }
            }
            ECL_OPCODE_INTERRUPT_STORED_ENEMY_VM => {
                let handle_idx = self.read_int(0);
                let interrupt = self.read_int(1) as i16;
                if handle_idx >= 0 && (handle_idx as usize) < self.enemy.anm_handles.len() {
                    let id = self.enemy.anm_handles[handle_idx as usize];
                    if let Some(vm) = self.world.anm.get_vm_mut(id) {
                        vm.pending_interrupt = interrupt;
                    }
                }
            }
            ECL_OPCODE_SET_ATTACHED_VM_FOLLOW_FROZEN => {
                self.enemy.secondary_control.freeze_attached_vm = self.read_int(0) != 0;
            }
            _ => {}
        }
        Flow::Advance
    }

    fn run(mut self) -> bool {
        'outer: loop {
            self.ins = self.ctx.current_instr;
            let mut exit_restart = false;
            let mut exit_retired = false;
            let mut exit_terminate = false;

            'dispatch: loop {
                if self.enemy.pending_ecl_subroutine_index >= 0 {
                    self.enter_registered_subroutine();
                    exit_restart = true;
                    break 'dispatch;
                }
                self.enemy.world_position = self.enemy.position.add(self.enemy.position_offset);
                if self.ctx.secondary_time.current > 0 {
                    self.ctx.secondary_time.decrement(1);
                    self.ctx.time.decrement(1);
                    break 'dispatch;
                }
                let Some(ins_off) = self.ins else {
                    break 'dispatch;
                };
                let Some(header) = self.current_header() else {
                    break 'dispatch;
                };
                self.ins_offset = ins_off;
                self.header = header;
                if self.ctx.time.current != header.time {
                    break 'dispatch;
                }
                let flow = self.exec_opcode();
                match flow {
                    Flow::Advance => {
                        self.ins = self.advance_from(ins_off);
                        continue 'dispatch;
                    }
                    Flow::Redispatch => continue 'dispatch,
                    Flow::Restart => {
                        exit_restart = true;
                        break 'dispatch;
                    }
                    Flow::RetireChild => {
                        exit_retired = true;
                        break 'dispatch;
                    }
                    Flow::Terminate => {
                        exit_terminate = true;
                        break 'dispatch;
                    }
                }
            }

            if exit_terminate {
                self.save_active();
                return false;
            }
            if exit_restart {
                continue 'outer;
            }
            if !exit_retired {
                self.frame_tail();
                let ins = self.ins;
                self.ctx.current_instr = ins;
                self.ctx.time.tick();
            }
            // Select the next live child context after the current index.
            let mut next_child = None;
            let start = (self.active_child_index + 1).max(0) as usize;
            for next in start..ENEMY_ECL_CHILD_SLOT_COUNT {
                if self
                    .enemy
                    .child_ecl_blocks
                    .get(next)
                    .and_then(|b| b.as_ref())
                    .is_some()
                {
                    next_child = Some(next);
                    break;
                }
            }
            if let Some(next) = next_child {
                self.save_active();
                let (ctx, stack, depth) = {
                    let block = self
                        .enemy
                        .child_ecl_blocks[next]
                        .as_mut()
                        .expect("child context selected");
                    (
                        std::mem::take(&mut block.ecl_context),
                        std::mem::take(&mut block.call_stack),
                        block.call_stack_depth,
                    )
                };
                self.ctx = ctx;
                self.stack = stack;
                self.depth = depth;
                self.owner = Owner::Child(next);
                self.active_child_index = next as i32;
                self.ctx.child_context_slot = (next + 1) as i32;
                self.ins = self.ctx.current_instr;
                continue 'outer;
            }
            // Restore the main context before movement/shot processing.
            if !matches!(self.owner, Owner::Main) {
                self.save_active();
                self.load_main();
            }
            self.enemy.update_movement();
            self.update_shot_and_anm();
            self.save_active();
            return true;
        }
    }
}

impl PhotoEnemy {
    /// `PhotoEnemy::ResolveFloat` (used by interpolation callbacks).
    pub fn resolve_float_no_world(&self, operand: f32) -> f32 {
        operand
    }
}

/// Kept for API reference; float operand resolution lives on [`EclRunner`].
pub fn resolve_float_enemy_value(enemy: &PhotoEnemy, operand: f32) -> f32 {
    enemy.resolve_float_no_world(operand)
}
