//! `PhotoStage.cpp`, `PhotoOverlay.cpp`: captured photo slots, score
//! breakdown display VMs, best-shot metadata and pixel capture.

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::front::{
    PHOTO_FRONT_SCRIPT_CAPTURED_STAR, PHOTO_FRONT_SCRIPT_CAPTURE_STAR_GLINT,
    PHOTO_FRONT_SCRIPT_EMPTY_STAR,
};
use crate::core::player::{
    PHOTO_ANM_SPRITE_DIGIT_ZERO, PHOTO_ANM_SCRIPT_CAPTURE_SCORE_DIGIT,
    PHOTO_ANM_SCRIPT_SCORE_BREAKDOWN, PLAYFIELD_SCREEN_BOTTOM, PLAYFIELD_SCREEN_LEFT,
    PLAYFIELD_SCREEN_RIGHT, PLAYFIELD_SCREEN_TOP, PhotoPlayer, photo_to_screen, rotate,
};
use crate::core::screen_effect::{ScreenEffect, ScreenEffectType};
use crate::core::task::{PhotoTask, ReplayMode};
use crate::core::types::Float3;
use crate::formats::score::{PhotoScoreBreakdown, RESULT_BEST_SHOT_BGR24_BYTES, RESULT_BEST_SHOT_FILE_MAGIC, RESULT_BEST_SHOT_PAYLOAD_COMMENT_AND_COMPRESSED_PIXELS, RESULT_BEST_SHOT_WRITER_GAME_VERSION_102A, ResultSaveData, SCENE_ATTEMPT_COUNT_MAX};

pub const PHOTO_STAGE_SLOT_LAYER_COUNT: usize = 6;
pub const PHOTO_STAGE_DISPLAY_VM_COUNT: usize = 80;
pub const PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT: usize = 10;
pub const PHOTO_STAGE_CAPTURE_SLOT_COUNT: usize = 11;
pub const PHOTO_STAGE_NO_BEST_SHOT: i32 = -1;

pub const PHOTO_CAPTURE_BEGIN_FRAME: i32 = 0;
pub const PHOTO_CAPTURE_TEXTURE_FRAME: i32 = 1;
pub const PHOTO_CAPTURE_SCORE_FRAME: i32 = 2;
pub const PHOTO_CAPTURE_ENTRY_INTERRUPT_FRAME: i32 = 10;
pub const PHOTO_CAPTURE_FINISH_FRAME: i32 = 35;

pub const PHOTO_SCORE_DIGIT_ADVANCE: f32 = 9.0;
pub const PHOTO_SCORE_VALUE_COLUMN_X: f32 = 90.0;
pub const PHOTO_SCORE_MULTIPLIER_COLUMN_X: f32 = 99.0;
pub const PHOTO_SCORE_HEADER_HEIGHT: f32 = 16.0;
pub const PHOTO_SCORE_ROW_HEIGHT: f32 = 12.0;
pub const PHOTO_SCORE_PANEL_PASS_MARGIN: f32 = 32.0;
pub const PHOTO_SCORE_PANEL_SIDE_X: f32 = 320.0;
pub const PHOTO_SCORE_ROW_DELAY_STEP: i32 = 4;
pub const PHOTO_SCORE_ROW_FADE_FRAMES: i32 = 16;
pub const PHOTO_SCORE_ROW_DIMMED_ALPHA: u8 = 0x20;
pub const PHOTO_SCORE_ROW_OPAQUE_ALPHA: u8 = 0xff;

pub const PHOTO_ALBUM_LEFT_X: f32 = 64.0;
pub const PHOTO_ALBUM_RIGHT_X: f32 = 576.0;
pub const PHOTO_ALBUM_ROW_SPACING: f32 = 80.0;
pub const PHOTO_ALBUM_STAR_BOTTOM_Y: f32 = 400.0;
pub const PHOTO_ALBUM_PHOTO_BOTTOM_Y: f32 = 440.0;
pub const PHOTO_ALBUM_STAR_RAISE_RATE: f32 = 0.4;
pub const PHOTO_ALBUM_GLINT_RAISE: f32 = 6.0;
pub const PHOTO_PRESENT_LEFT_X: f32 = 160.0;
pub const PHOTO_PRESENT_RIGHT_X: f32 = 352.0;
pub const PHOTO_PRESENT_Y: f32 = 80.0;
pub const PHOTO_CAPTURE_TEXTURE_SIZE: f32 = 256.0;
pub const PHOTO_SHUTTER_FLASH_COLOR: u32 = 0xc0ff_afcf;
pub const PHOTO_ALBUM_ROWS: usize = 5;
pub const PHOTO_CAPTURE_BORDER: i32 = 3;
pub const PHOTO_CAPTURE_BORDER_BOTH_SIDES: i32 = 6;
pub const PHOTO_CAPTURE_BORDER_BYTE: u8 = 0xff;
pub const PHOTO_BLANK_CAPTURE_WIDTH: i32 = 64;
pub const PHOTO_BLANK_CAPTURE_HEIGHT: i32 = 48;
pub const PHOTO_SHUTTER_FLASH_FRAMES: i32 = 15;

// Sprite constants from PhotoAnmScript.hpp.
pub const PHOTO_ANM_SPRITE_BOSS_SHOT: i32 = 0x1f;
pub const PHOTO_ANM_SPRITE_SELF_SHOT: i32 = 0x20;
pub const PHOTO_ANM_SPRITE_TWO_SHOT: i32 = 0x21;
pub const PHOTO_ANM_SPRITE_NICE_SHOT: i32 = 0x22;
pub const PHOTO_ANM_SPRITE_RISK_SHOT: i32 = 0x23;
pub const PHOTO_ANM_SPRITE_GEOMETRIC: i32 = 0x24;
pub const PHOTO_ANM_SPRITE_RED_SHOT: i32 = 0x25;
pub const PHOTO_ANM_SPRITE_PURPLE_SHOT: i32 = 0x26;
pub const PHOTO_ANM_SPRITE_BLUE_SHOT: i32 = 0x27;
pub const PHOTO_ANM_SPRITE_CYAN_SHOT: i32 = 0x28;
pub const PHOTO_ANM_SPRITE_GREEN_SHOT: i32 = 0x29;
pub const PHOTO_ANM_SPRITE_YELLOW_SHOT: i32 = 0x2a;
pub const PHOTO_ANM_SPRITE_ORANGE_SHOT: i32 = 0x2b;
pub const PHOTO_ANM_SPRITE_COLORFUL_SHOT: i32 = 0x2c;
pub const PHOTO_ANM_SPRITE_RAINBOW_SHOT: i32 = 0x2d;
pub const PHOTO_ANM_SPRITE_EMPTY_SHOT: i32 = 0x2e;
pub const PHOTO_ANM_SPRITE_SOLO_SHOT: i32 = 0x2f;
pub const PHOTO_ANM_SPRITE_LONELY_SHOT: i32 = 0x30;
pub const PHOTO_ANM_SPRITE_MISS_SHOT: i32 = 0x31;
pub const PHOTO_ANM_SPRITE_COUNTER_FLASH: i32 = 0x32;
pub const PHOTO_ANM_SPRITE_DECIMAL_POINT: i32 = 0x1a;

pub const PHOTO_BONUS_NO_BULLETS: i32 = 100;
pub const PHOTO_BONUS_COLOR_SHOT: i32 = 300;
pub const PHOTO_BONUS_COLORFUL_SHOT: i32 = 900;
pub const PHOTO_BONUS_RAINBOW_SHOT: i32 = 2100;

pub const PHOTO_OVERLAY_COLOR: u32 = 0xffff_ffff;
pub const PHOTO_OVERLAY_RECORD_COLOR: u32 = 0xffff_ff00;
pub const PHOTO_OVERLAY_BEST_COLOR: u32 = 0xffff_e080;

pub const PHOTO_CAPTURE_RESULT_SCRIPT_OFFSET: i32 = 1;
pub const PHOTO_CAPTURE_DISPLAY_SCRIPT_STRIDE: i32 = 2;
pub const PHOTO_CAPTURE_DISPLAY_PULSE: i16 = 2;
pub const PHOTO_CAPTURE_DISPLAY_RESTORE: i16 = 3;

#[derive(Clone, Debug)]
pub struct PhotoStageSlot {
    pub primary_vms: [AnmVm; PHOTO_STAGE_SLOT_LAYER_COUNT],
    pub overlay_vms: [AnmVm; PHOTO_STAGE_SLOT_LAYER_COUNT],
    pub score_breakdown: PhotoScoreBreakdown,
    pub score: i32,
    pub timestamp: i32,
    pub slow_rate: f32,
    pub width: i32,
    pub height: i32,
    pub comment: Vec<u8>,
}

impl Default for PhotoStageSlot {
    fn default() -> Self {
        Self {
            primary_vms: std::array::from_fn(|_| AnmVm::default()),
            overlay_vms: std::array::from_fn(|_| AnmVm::default()),
            score_breakdown: PhotoScoreBreakdown::default(),
            score: 0,
            timestamp: 0,
            slow_rate: 0.0,
            width: 0,
            height: 0,
            comment: vec![0u8; 0x50],
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoStageCapture {
    pub entry_vms: [u32; PHOTO_STAGE_CAPTURE_SLOT_COUNT],
    pub position: Float3,
    pub width: i32,
    pub height: i32,
    pub slot: usize,
}

impl Default for PhotoStageCapture {
    fn default() -> Self {
        Self {
            entry_vms: [0; PHOTO_STAGE_CAPTURE_SLOT_COUNT],
            position: Float3::ZERO,
            width: 0,
            height: 0,
            slot: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoStage {
    pub capture: PhotoStageCapture,
    pub slots: Vec<PhotoStageSlot>,
    pub captured_photo_vms: [u32; PHOTO_STAGE_CAPTURE_SLOT_COUNT],
    pub display_vms: Vec<AnmVm>,
    pub display_boundary: Float3,
    pub score_multiplier: f32,
    pub anm: Option<LoadedId>,
    pub front_anm: Option<LoadedId>,
    pub capturing: bool,
    pub blank_capture: bool,
    pub first_capture_frame: bool,
    pub player_passed: bool,
    pub capture_frame: i32,
    pub slot_pixels: Vec<Option<Vec<u8>>>,
    pub flash_requested: bool,
    pub clear_bullets_requested: bool,
    pub check_effects_requested: bool,
}

impl Default for PhotoStage {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoStage {
    pub fn new() -> Self {
        Self {
            capture: PhotoStageCapture::default(),
            slots: vec![PhotoStageSlot::default(); PHOTO_STAGE_CAPTURE_SLOT_COUNT],
            captured_photo_vms: [0; PHOTO_STAGE_CAPTURE_SLOT_COUNT],
            display_vms: vec![AnmVm::default(); PHOTO_STAGE_DISPLAY_VM_COUNT],
            display_boundary: Float3::ZERO,
            score_multiplier: 1.0,
            anm: None,
            front_anm: None,
            capturing: false,
            blank_capture: false,
            first_capture_frame: false,
            player_passed: false,
            capture_frame: 0,
            slot_pixels: vec![None; PHOTO_STAGE_CAPTURE_SLOT_COUNT],
            flash_requested: false,
            clear_bullets_requested: false,
            check_effects_requested: false,
        }
    }

    pub fn initialize(&mut self, photo_anm: LoadedId) {
        self.anm = Some(photo_anm);
        self.score_multiplier = 1.0;
    }

    fn push_display_vm(&mut self, anm: &mut AnmManager, photo_anm: LoadedId, pos: Float3, sprite: i32, row_delay: i32) {
        let mut vm = AnmVm::default();
        vm.initialize();
        anm.initialize_vm_ref(&mut vm, photo_anm, PHOTO_ANM_SCRIPT_SCORE_BREAKDOWN);
        anm.set_sprite(&mut vm, sprite);
        vm.position_offset = pos;
        vm.int_var[0] = row_delay;
        vm.counter_var[1] = 1;
        if let Some(empty) = self.display_vms.iter_mut().find(|v| v.current_instruction.is_none()) {
            *empty = vm;
        }
    }

    #[allow(clippy::needless_range_loop)]
    pub fn build_slot(&mut self, anm: &mut AnmManager, slot_index: usize) {
        let Some(photo_anm) = self.anm else {
            return;
        };
        if slot_index >= self.slots.len() {
            return;
        }
        // Copy values locally to avoid borrow conflicts while building VMs.
        let score = self.slots[slot_index].score;
        let data = self.slots[slot_index].score_breakdown;
        let entry_pos = if slot_index == PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT {
            None
        } else {
            let photo_bottom = PHOTO_ALBUM_PHOTO_BOTTOM_Y
                - (slot_index % PHOTO_ALBUM_ROWS) as f32 * PHOTO_ALBUM_ROW_SPACING;
            Some(Float3::new(
                if slot_index >= PHOTO_ALBUM_ROWS {
                    PHOTO_ALBUM_RIGHT_X
                } else {
                    PHOTO_ALBUM_LEFT_X
                },
                photo_bottom,
                0.0,
            ))
        };
        // SavePhoto passes the actual presentation position; build_slot
        // receives it through capture metadata.
        let photo_pos = self.capture.position;
        let mut display_pos = photo_pos;
        let photo_pos_copy = display_pos;
        if let Some(entry) = entry_pos {
            let mut digit_coords = entry;
            let digit_val = score / 100000;
            let mut leading = false;
            if digit_val != 0 {
                let mut vm = AnmVm::default();
                vm.initialize();
                anm.initialize_vm_ref(&mut vm, photo_anm, PHOTO_ANM_SCRIPT_CAPTURE_SCORE_DIGIT);
                anm.set_sprite(&mut vm, digit_val + PHOTO_ANM_SPRITE_DIGIT_ZERO);
                leading = true;
                digit_coords.x += PHOTO_SCORE_DIGIT_ADVANCE;
                self.slots[slot_index].overlay_vms[0] = vm;
            } else {
                self.slots[slot_index].overlay_vms[0].position_offset = digit_coords;
                digit_coords.x += PHOTO_SCORE_DIGIT_ADVANCE;
            }
            self.slots[slot_index].overlay_vms[0].position_offset = entry;
            for i in 1..6 {
                let divisor = match i {
                    1 => 10000,
                    2 => 1000,
                    3 => 100,
                    4 => 10,
                    _ => 1,
                };
                let digit = (score / divisor) % 10;
                let init_vm = digit != 0 || leading || i >= 4;
                if init_vm {
                    let mut vm = AnmVm::default();
                    vm.initialize();
                    anm.initialize_vm_ref(&mut vm, photo_anm, PHOTO_ANM_SCRIPT_CAPTURE_SCORE_DIGIT);
                    anm.set_sprite(&mut vm, digit + PHOTO_ANM_SPRITE_DIGIT_ZERO);
                    if i < 4 && digit != 0 {
                        leading = true;
                    }
                    self.slots[slot_index].overlay_vms[i] = vm;
                }
                self.slots[slot_index].overlay_vms[i].position_offset = digit_coords;
                digit_coords.x += PHOTO_SCORE_DIGIT_ADVANCE;
            }
        }
        display_pos.y += PHOTO_SCORE_HEADER_HEIGHT;
        let mut row_delay = PHOTO_SCORE_ROW_DELAY_STEP;
        self.display_vms = vec![AnmVm::default(); PHOTO_STAGE_DISPLAY_VM_COUNT];
        self.player_passed = false;

        let rows: [(u32, i32, i32); 15] = [
            (PhotoScoreBreakdown::SHOW_GEOMETRIC, PHOTO_ANM_SPRITE_GEOMETRIC, 0),
            (PhotoScoreBreakdown::RED, PHOTO_ANM_SPRITE_RED_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::PURPLE, PHOTO_ANM_SPRITE_PURPLE_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::BLUE, PHOTO_ANM_SPRITE_BLUE_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::CYAN, PHOTO_ANM_SPRITE_CYAN_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::GREEN, PHOTO_ANM_SPRITE_GREEN_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::YELLOW, PHOTO_ANM_SPRITE_YELLOW_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::ORANGE, PHOTO_ANM_SPRITE_ORANGE_SHOT, PHOTO_BONUS_COLOR_SHOT),
            (PhotoScoreBreakdown::COLORFUL, PHOTO_ANM_SPRITE_COLORFUL_SHOT, PHOTO_BONUS_COLORFUL_SHOT),
            (PhotoScoreBreakdown::RAINBOW, PHOTO_ANM_SPRITE_RAINBOW_SHOT, PHOTO_BONUS_RAINBOW_SHOT),
            (PhotoScoreBreakdown::EMPTY, PHOTO_ANM_SPRITE_EMPTY_SHOT, 0),
            (PhotoScoreBreakdown::NO_BULLETS, PHOTO_ANM_SPRITE_SOLO_SHOT, PHOTO_BONUS_NO_BULLETS),
            (PhotoScoreBreakdown::SHOW_LONELY, PHOTO_ANM_SPRITE_LONELY_SHOT, PHOTO_BONUS_NO_BULLETS),
            (PhotoScoreBreakdown::SHOW_MISS, PHOTO_ANM_SPRITE_MISS_SHOT, 0),
            (PhotoScoreBreakdown::SHOW_COUNTER_FLASH, PHOTO_ANM_SPRITE_COUNTER_FLASH, 0),
        ];
        for (bit, sprite, value) in rows {
            if data.flag_bits & bit != 0 {
                self.push_display_vm(anm, photo_anm, display_pos, sprite, row_delay);
                if value != 0 {
                    display_pos.x += PHOTO_SCORE_VALUE_COLUMN_X;
                    if value >= 1000 {
                        self.push_display_vm(anm, photo_anm, display_pos, (value / 1000) % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
                    }
                    display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
                    if value >= 100 {
                        self.push_display_vm(anm, photo_anm, display_pos, (value / 100) % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
                    }
                    display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
                    if value >= 10 {
                        self.push_display_vm(anm, photo_anm, display_pos, (value / 10) % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
                    }
                    display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
                    self.push_display_vm(anm, photo_anm, display_pos, value % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
                }
                display_pos.x = photo_pos_copy.x;
                display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
                row_delay += PHOTO_SCORE_ROW_DELAY_STEP;
            }
        }
        if data.flag_bits & PhotoScoreBreakdown::NEARBY_BONUS != 0 {
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_RISK_SHOT, row_delay);
            if data.nearby_target_bonus != 0 {
                display_pos.x += PHOTO_SCORE_VALUE_COLUMN_X;
                let value = data.nearby_target_bonus;
                for div in [1000, 100, 10, 1] {
                    if value >= div || div == 1 {
                        self.push_display_vm(anm, photo_anm, display_pos, (value / div) % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
                    }
                    display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
                }
            }
            display_pos.x = photo_pos_copy.x;
            display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
            row_delay += PHOTO_SCORE_ROW_DELAY_STEP;
        }
        if data.flag_bits & PhotoScoreBreakdown::ENEMY_PHOTOGRAPHED != 0 {
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_BOSS_SHOT, row_delay);
            display_pos.x += PHOTO_SCORE_MULTIPLIER_COLUMN_X;
            let v = (data.enemy_distance_multiplier * 10.0) as i32;
            self.push_display_vm(anm, photo_anm, display_pos, v / 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DECIMAL_POINT, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, v % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
            display_pos.x = photo_pos_copy.x;
            display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
            row_delay += PHOTO_SCORE_ROW_DELAY_STEP;
        }
        if data.flag_bits & PhotoScoreBreakdown::SELF_PHOTOGRAPHED != 0 {
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_SELF_SHOT, row_delay);
            display_pos.x += PHOTO_SCORE_MULTIPLIER_COLUMN_X;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DIGIT_ZERO + 1, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DECIMAL_POINT, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DIGIT_ZERO + 2, row_delay);
            display_pos.x = photo_pos_copy.x;
            display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
            row_delay += PHOTO_SCORE_ROW_DELAY_STEP;
        }
        if data.flag_bits & PhotoScoreBreakdown::TWO_SHOT != 0 {
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_TWO_SHOT, row_delay);
            display_pos.x += PHOTO_SCORE_MULTIPLIER_COLUMN_X;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DIGIT_ZERO + 1, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DECIMAL_POINT, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DIGIT_ZERO + 5, row_delay);
            display_pos.x = photo_pos_copy.x;
            display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
            row_delay += PHOTO_SCORE_ROW_DELAY_STEP;
        }
        if data.flag_bits & PhotoScoreBreakdown::BOSS_RATE_APPLIED != 0 {
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_NICE_SHOT, row_delay);
            display_pos.x += PHOTO_SCORE_MULTIPLIER_COLUMN_X;
            let v = (data.boss_rate_multiplier * 10.0) as i32;
            self.push_display_vm(anm, photo_anm, display_pos, v / 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, PHOTO_ANM_SPRITE_DECIMAL_POINT, row_delay);
            display_pos.x += PHOTO_SCORE_DIGIT_ADVANCE;
            self.push_display_vm(anm, photo_anm, display_pos, v % 10 + PHOTO_ANM_SPRITE_DIGIT_ZERO, row_delay);
            display_pos.x = photo_pos_copy.x;
            display_pos.y += PHOTO_SCORE_ROW_HEIGHT;
        }
        self.display_boundary = display_pos;
    }

    #[allow(clippy::too_many_arguments, clippy::result_unit_err)]
    pub fn save_photo(
        &mut self,
        anm: &mut AnmManager,
        task: &mut PhotoTask,
        player: &PhotoPlayer,
        slot_index: usize,
        position: Float3,
        width: i32,
        height: i32,
        score: i32,
        score_data: &PhotoScoreBreakdown,
    ) -> Result<(), ()> {
        if self.capturing || slot_index >= self.slots.len() {
            return Err(());
        }
        self.capturing = true;
        task.capture_active = true;
        self.capture_frame = PHOTO_CAPTURE_BEGIN_FRAME;
        self.capture.position = position;
        self.capture.width = width;
        self.capture.height = height;
        self.capture.slot = slot_index;
        let start_x = if player.player_position.y < 224.0 && player.player_position.x < 0.0 {
            PHOTO_PRESENT_RIGHT_X
        } else {
            PHOTO_PRESENT_LEFT_X
        };
        let photo_position = Float3::new(start_x, PHOTO_PRESENT_Y, 0.0);
        self.slots[slot_index].score = score;
        self.slots[slot_index].score_breakdown = *score_data;
        // Build uses the presentation position; temporarily store it in
        // capture.position for Build compatibility.
        let old_position = self.capture.position;
        // Build display VMs manually using the presentation position.
        self.build_slot_with_position(anm, slot_index, photo_position);
        self.capture.position = old_position;
        Ok(())
    }

    fn build_slot_with_position(&mut self, anm: &mut AnmManager, slot_index: usize, photo_position: Float3) {
        let saved = self.capture.position;
        self.capture.position = photo_position;
        self.build_slot(anm, slot_index);
        self.capture.position = saved;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        rec: &mut crate::out::drawlist::Recorder,
        task: &mut PhotoTask,
        player: &PhotoPlayer,
        save: &mut ResultSaveData,
        group: usize,
        scene: usize,
        best_shot_index: usize,
        replay_mode: ReplayMode,
        last_frame_rgba: Option<&[u8]>,
        frame_width: u32,
        frame_height: u32,
        timestamp: i32,
        slow_rate: f32,
        effects_to_spawn: &mut Vec<ScreenEffect>,
    ) {
        self.flash_requested = false;
        self.clear_bullets_requested = false;
        self.check_effects_requested = false;
        let Some(photo_anm) = self.anm else {
            return;
        };
        if self.capture.entry_vms[0] == 0
            && player.camera.photo_limit > 0
            && let Some(front_anm) = self.front_anm
        {
            for index in 0..(player.camera.photo_limit as usize).min(self.capture.entry_vms.len()) {
                let target = Float3::new(
                    if index < PHOTO_ALBUM_ROWS {
                        PHOTO_ALBUM_LEFT_X
                    } else {
                        PHOTO_ALBUM_RIGHT_X
                    },
                    PHOTO_ALBUM_STAR_BOTTOM_Y
                        - (index % PHOTO_ALBUM_ROWS) as f32 * PHOTO_ALBUM_ROW_SPACING,
                    0.0,
                );
                self.capture.entry_vms[index] = anm.create_vm_at_screen(
                    front_anm,
                    PHOTO_FRONT_SCRIPT_EMPTY_STAR,
                    target,
                    0,
                );
            }
        }
        for slot in &mut self.slots {
            for vm in &mut slot.primary_vms {
                anm.execute_standalone_vm(vm);
            }
            for vm in &mut slot.overlay_vms {
                anm.execute_standalone_vm(vm);
            }
        }
        if self.capturing {
            match self.capture_frame {
                PHOTO_CAPTURE_TEXTURE_FRAME => {
                    let slot = self.capture.slot;
                    self.blank_capture = self.capture.width <= 0;
                    let rect = if self.blank_capture {
                        self.capture.width = PHOTO_BLANK_CAPTURE_WIDTH;
                        self.capture.height = PHOTO_BLANK_CAPTURE_HEIGHT;
                        None
                    } else {
                        let screen = photo_to_screen(self.capture.position);
                        let rect = capture_source_rect(
                            screen.x as i32,
                            screen.y as i32,
                            self.capture.width,
                            self.capture.height,
                        );
                        self.capture.width = rect.width;
                        self.capture.height = rect.height;
                        Some(rect)
                    };
                    let cap_w = self.capture.width;
                    let cap_h = self.capture.height;
                    let mut rgba = vec![0u8; (cap_w.max(0) * cap_h.max(0) * 4) as usize];
                    for y in 0..cap_h.max(0) {
                        for x in 0..cap_w.max(0) {
                            let border = x < PHOTO_CAPTURE_BORDER
                                || x >= cap_w - PHOTO_CAPTURE_BORDER
                                || y < PHOTO_CAPTURE_BORDER
                                || y >= cap_h - PHOTO_CAPTURE_BORDER;
                            let idx = ((y * cap_w + x) * 4) as usize;
                            if border {
                                rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                            } else if let Some(rect) = rect
                                && let Some(frame) = last_frame_rgba
                                && frame.len()
                                    >= (frame_width as usize * frame_height as usize * 4)
                            {
                                let sx = (rect.left + x - PHOTO_CAPTURE_BORDER)
                                    .clamp(0, frame_width as i32 - 1);
                                let sy = (rect.top + y - PHOTO_CAPTURE_BORDER)
                                    .clamp(0, frame_height as i32 - 1);
                                let si = ((sy as u32 * frame_width + sx as u32) * 4) as usize;
                                rgba[idx..idx + 4].copy_from_slice(&frame[si..si + 4]);
                            }
                        }
                    }
                    let rgba_saved = rgba.clone();
                    self.slot_pixels[slot] = Some(rgba_saved);
                    // Update photo.anm capture texture slot on its fixed
                    // 256x256 render-target surface; keep UVs normalized to it.
                    if let Some(loaded) = anm.loaded(photo_anm) {
                        if let Some(&tex_id) = loaded.textures.get(slot) {
                            let mut canvas = vec![0u8; 256 * 256 * 4];
                            let row_bytes = cap_w.max(0) as usize * 4;
                            for y in 0..cap_h.max(0) as usize {
                                let src = y * row_bytes;
                                let dst = y * 256 * 4;
                                if src + row_bytes <= rgba.len()
                                    && dst + row_bytes <= canvas.len()
                                {
                                    canvas[dst..dst + row_bytes]
                                        .copy_from_slice(&rgba[src..src + row_bytes]);
                                }
                            }
                            rec.set_texture(
                                tex_id,
                                crate::out::drawlist::TextureData {
                                    width: 256,
                                    height: 256,
                                    rgba: std::sync::Arc::from(canvas),
                                    label: Some(format!("capture{slot}")),
                                },
                            );
                        }
                    }
                    if self.captured_photo_vms[slot] != 0 {
                        anm.mark_for_deletion(self.captured_photo_vms[slot]);
                    }
                    let script = slot as i32 * PHOTO_CAPTURE_DISPLAY_SCRIPT_STRIDE;
                    self.captured_photo_vms[slot] = anm.create_vm_variant0(photo_anm, script, 0);
                    if let Some(vm) = anm.get_vm_mut(self.captured_photo_vms[slot]) {
                        if let Some(sprite) = vm.loaded_sprite.as_mut() {
                            sprite.u_end = cap_w as f32 / PHOTO_CAPTURE_TEXTURE_SIZE;
                            sprite.v_end = cap_h as f32 / PHOTO_CAPTURE_TEXTURE_SIZE;
                        }
                        vm.sprite_width = cap_w as f32;
                        vm.sprite_height = cap_h as f32;
                    }
                    let screen_pos = photo_to_screen(self.capture.position);
                    anm.set_position(self.captured_photo_vms[slot], screen_pos);
                    task.capture_active = false;
                    task.captured_photo_active = true;
                }
                PHOTO_CAPTURE_SCORE_FRAME => {
                    if !self.blank_capture {
                        effects_to_spawn.push(ScreenEffect::register(
                            ScreenEffectType::ArcadePulse,
                            PHOTO_SHUTTER_FLASH_FRAMES,
                            1,
                            PHOTO_SHUTTER_FLASH_COLOR as i32,
                            0,
                            0,
                        ));
                        let slot = self.capture.slot;
                        let sd = self.slots[slot].score_breakdown;
                        if sd.flag_bits & PhotoScoreBreakdown::ENEMY_PHOTOGRAPHED != 0 {
                            task.score += self.slots[slot].score;
                        }
                        if replay_mode == ReplayMode::Record {
                            if save.score_entries[best_shot_index].attempt_count < SCENE_ATTEMPT_COUNT_MAX {
                                save.score_entries[best_shot_index].attempt_count += 1;
                            }
                            self.slots[slot].timestamp = timestamp;
                            self.slots[slot].slow_rate = slow_rate;
                            save.best_shot_records[best_shot_index].slow_rate = slow_rate;
                            self.slots[slot].width = self.capture.width;
                            self.slots[slot].height = self.capture.height;
                            let current_best = save.score_entries[best_shot_index].score_breakdown.final_score;
                            let locked = save.score_entries[best_shot_index].flag_bits.best_shot_locked();
                            if !locked && self.slots[slot].score > current_best {
                                let pixels = self.convert_pixels_for_bestshot(
                                    slot,
                                    RESULT_BEST_SHOT_BGR24_BYTES,
                                );
                                save.score_entries[best_shot_index].score_breakdown = sd;
                                let rec = &mut save.best_shot_records[best_shot_index];
                                rec.valid = 1;
                                rec.magic = RESULT_BEST_SHOT_FILE_MAGIC;
                                rec.width = self.capture.width as u16;
                                rec.height = self.capture.height as u16;
                                rec.score = self.slots[slot].score;
                                rec.group = (group + 1) as u16;
                                rec.scene = (scene + 1) as u16;
                                rec.payload_format = RESULT_BEST_SHOT_PAYLOAD_COMMENT_AND_COMPRESSED_PIXELS;
                                rec.writer_game_version = RESULT_BEST_SHOT_WRITER_GAME_VERSION_102A;
                                rec.bytes_per_pixel = RESULT_BEST_SHOT_BGR24_BYTES;
                                save.score_entries[best_shot_index].best_shot_slow_rate = self.slots[slot].slow_rate;
                                save.score_entries[best_shot_index].capture_time = timestamp;
                                rec.comment = self.slots[slot].comment.clone();
                                rec.photo_index = if slot != PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT {
                                    slot as i32
                                } else {
                                    -1
                                };
                                rec.pixel_data = Some(pixels);
                            }
                        }
                        self.check_effects_requested = true;
                        self.clear_bullets_requested = true;
                    }
                }
                PHOTO_CAPTURE_ENTRY_INTERRUPT_FRAME => {
                    if !self.blank_capture && self.capture.slot != PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT {
                        let closing = (player.camera.photo_index - 1).max(0) as usize;
                        if let Some(&id) = self.capture.entry_vms.get(closing)
                            && id != 0
                        {
                            anm.set_pending_interrupt(id, crate::core::front::PHOTO_FRONT_STAR_FADE_OUT);
                        }
                    }
                }
                PHOTO_CAPTURE_FINISH_FRAME => {
                    if !self.blank_capture
                        && self.capture.slot != PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT
                        && let Some(front_anm) = self.front_anm
                    {
                        let entry_index = (player.camera.photo_index - 1).max(0) as usize;
                        if let Some(&old_id) = self.capture.entry_vms.get(entry_index)
                            && old_id != 0
                        {
                            anm.set_pending_interrupt(
                                old_id,
                                crate::core::front::PHOTO_FRONT_STAR_FADE_OUT,
                            );
                        }
                        let completed_id = self.captured_photo_vms
                            .get(self.capture.slot)
                            .copied()
                            .unwrap_or(0);
                        let (height, rotation, center) = anm
                            .get_vm_mut(completed_id)
                            .map(|vm| (vm.sprite_height, vm.rotation.z, vm.position))
                            .unwrap_or((0.0, 0.0, Float3::ZERO));
                        let local = Float3::new(
                            0.0,
                            -height * PHOTO_ALBUM_STAR_RAISE_RATE / 2.0,
                            0.0,
                        );
                        let mut slot_position = Float3::ZERO;
                        rotate(&mut slot_position, local, rotation);
                        slot_position = slot_position.add(center);
                        let new_id = anm.create_vm_at_screen(
                            front_anm,
                            PHOTO_FRONT_SCRIPT_CAPTURED_STAR,
                            slot_position,
                            0,
                        );
                        if let Some(slot) = self.capture.entry_vms.get_mut(entry_index) {
                            *slot = new_id;
                        }
                        let mut glint_position = slot_position;
                        glint_position.y -= PHOTO_ALBUM_GLINT_RAISE;
                        let _ = anm.create_vm_at_screen(
                            front_anm,
                            PHOTO_FRONT_SCRIPT_CAPTURE_STAR_GLINT,
                            glint_position,
                            0,
                        );
                    }
                    task.captured_photo_active = false;
                    self.capturing = false;
                }
                _ => {}
            }
            self.capture_frame += 1;
            self.first_capture_frame = self.capture_frame == PHOTO_CAPTURE_TEXTURE_FRAME;
        } else {
            self.first_capture_frame = false;
        }

        if !self.player_passed {
            if self.display_boundary.y + PHOTO_SCORE_PANEL_PASS_MARGIN > player.player_position.y
                && ((self.display_boundary.x < PHOTO_SCORE_PANEL_SIDE_X && player.player_position.x < 0.0)
                    || (self.display_boundary.x >= PHOTO_SCORE_PANEL_SIDE_X && player.player_position.x >= 0.0))
            {
                self.player_passed = true;
                for vm in &mut self.display_vms {
                    if vm.counter_var[1] != 0 {
                        set_display_alpha(vm, PHOTO_SCORE_ROW_DIMMED_ALPHA);
                    }
                }
            }
        } else if !(self.display_boundary.y + PHOTO_SCORE_PANEL_PASS_MARGIN > player.player_position.y
            && ((self.display_boundary.x < PHOTO_SCORE_PANEL_SIDE_X && player.player_position.x < 0.0)
                || (self.display_boundary.x >= PHOTO_SCORE_PANEL_SIDE_X && player.player_position.x >= 0.0)))
        {
            self.player_passed = false;
            for vm in &mut self.display_vms {
                if vm.counter_var[1] != 0 {
                    set_display_alpha(vm, PHOTO_SCORE_ROW_OPAQUE_ALPHA);
                }
            }
        }
        for vm in &mut self.display_vms {
            anm.execute_standalone_vm(vm);
        }
    }

    fn convert_pixels_for_bestshot(&self, slot: usize, bytes_per_pixel: u8) -> Vec<u8> {
        let Some(rgba) = &self.slot_pixels[slot] else {
            return Vec::new();
        };
        let total = rgba.len() / 4;
        if bytes_per_pixel == RESULT_BEST_SHOT_BGR24_BYTES {
            let mut out = Vec::with_capacity(total * 3);
            for px in rgba.as_chunks::<4>().0 {
                out.push(px[2]);
                out.push(px[1]);
                out.push(px[0]);
            }
            out
        } else {
            let mut out = Vec::with_capacity(total * 2);
            for px in rgba.as_chunks::<4>().0 {
                let b = (px[2] >> 4) & 0xf;
                let g = (px[1] >> 4) & 0xf;
                let r = (px[0] >> 4) & 0xf;
                let a: u8 = 0xf;
                let v: u16 = (u16::from(a) << 12) | (u16::from(r) << 8) | (u16::from(g) << 4) | u16::from(b);
                out.extend_from_slice(&v.to_le_bytes());
            }
            out
        }
    }

    pub fn capture_photo_pixels(&self, photo_index: i32, bytes_per_pixel: u8) -> Vec<u8> {
        if photo_index < 0 || photo_index as usize >= self.slot_pixels.len() {
            return Vec::new();
        }
        self.convert_pixels_for_bestshot(photo_index as usize, bytes_per_pixel)
    }

    pub fn find_best_shot(&self) -> i32 {
        let mut best = PHOTO_STAGE_NO_BEST_SHOT;
        let mut best_score = PHOTO_STAGE_NO_BEST_SHOT;
        for (i, slot) in self.slots.iter().enumerate() {
            if slot.score > best_score {
                best_score = slot.score;
                best = i as i32;
            }
        }
        best
    }

    pub fn draw(
        &self,
        anm: &mut AnmManager,
        rec: &mut crate::out::drawlist::Recorder,
        task: &PhotoTask,
        saved_best_score: i32,
    ) {
        if task.gameplay_load_active {
            return;
        }
        let mut best_slot = 0usize;
        let mut best_score = 0;
        for (i, slot) in self.slots.iter().enumerate() {
            if slot.score > best_score {
                best_score = slot.score;
                best_slot = i;
            }
        }
        for vm in &self.display_vms {
            let mut vm = vm.clone();
            anm.draw_external_vm(&mut vm, rec);
        }
        for (photo, slot) in self.slots.iter().enumerate() {
            for layer in 0..PHOTO_STAGE_SLOT_LAYER_COUNT {
                let mut vm = slot.overlay_vms[layer].clone();
                let color = if best_slot != photo {
                    PHOTO_OVERLAY_COLOR
                } else if slot.score >= saved_best_score {
                    PHOTO_OVERLAY_RECORD_COLOR
                } else {
                    PHOTO_OVERLAY_BEST_COLOR
                };
                vm.primary_color = crate::core::types::Color::from_argb(color);
                anm.draw_external_vm(&mut vm, rec);
            }
        }
    }
}

fn set_display_alpha(vm: &mut AnmVm, final_alpha: u8) {
    let initial = vm.primary_color.a;
    vm.primary_color_interpolation.duration = PHOTO_SCORE_ROW_FADE_FRAMES;
    vm.primary_color_interpolation.mode = 0;
    vm.primary_color_interpolation.initial = crate::core::types::Int3::new(0, 0, 0);
    vm.primary_alpha_interpolation.duration = PHOTO_SCORE_ROW_FADE_FRAMES;
    vm.primary_alpha_interpolation.mode = 0;
    vm.primary_alpha_interpolation.initial = i32::from(initial);
    vm.primary_alpha_interpolation.final_value = i32::from(final_alpha);
    vm.primary_alpha_interpolation.timer.set_current(0);
}

/// Clamped source rectangle copied from the backbuffer into a capture slot.
/// Matches `PhotoStage::Update` frame `PHOTO_CAPTURE_TEXTURE_FRAME`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CaptureSourceRect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

fn capture_source_rect(screen_x: i32, screen_y: i32, width: i32, height: i32) -> CaptureSourceRect {
    let mut left = screen_x - (width - PHOTO_CAPTURE_BORDER_BOTH_SIDES) / 2;
    let mut right = left - PHOTO_CAPTURE_BORDER_BOTH_SIDES + width;
    if left < PLAYFIELD_SCREEN_LEFT {
        left = PLAYFIELD_SCREEN_LEFT;
    }
    if right >= PLAYFIELD_SCREEN_RIGHT {
        right = PLAYFIELD_SCREEN_RIGHT - 1;
    }
    let mut top = screen_y - (height - PHOTO_CAPTURE_BORDER_BOTH_SIDES) / 2;
    let mut bottom = top - PHOTO_CAPTURE_BORDER_BOTH_SIDES + height;
    if top < PLAYFIELD_SCREEN_TOP {
        top = PLAYFIELD_SCREEN_TOP;
    }
    if bottom >= PLAYFIELD_SCREEN_BOTTOM {
        bottom = PLAYFIELD_SCREEN_BOTTOM - 1;
    }
    CaptureSourceRect {
        left,
        top,
        width: right - left + PHOTO_CAPTURE_BORDER_BOTH_SIDES,
        height: bottom - top + PHOTO_CAPTURE_BORDER_BOTH_SIDES,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_source_rect_clamps_to_playfield() {
        assert_eq!(
            capture_source_rect(320, 240, 256, 192),
            CaptureSourceRect { left: 195, top: 147, width: 256, height: 192 }
        );
        assert_eq!(
            capture_source_rect(140, 30, 256, 192),
            CaptureSourceRect { left: 128, top: 16, width: 143, height: 113 }
        );
        assert_eq!(
            capture_source_rect(500, 450, 256, 192),
            CaptureSourceRect { left: 375, top: 357, width: 142, height: 112 }
        );
    }
}
