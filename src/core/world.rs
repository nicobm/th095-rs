//! Central gameplay owner and frame orchestration (`PhotoGameTask`,
//! `PhotoGame.cpp`, `EnemyManagerUpdate.cpp`).

use crate::core::anm::{AnmManager, F_DRAW_ENABLED, LoadedId};
use crate::core::ascii::AsciiManager;
use crate::core::background::Background;
use crate::core::bullet::{
    PHOTO_BULLET_STATE_INACTIVE, PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND, PhotoBulletManager,
    PhotoBulletSpawnDescriptor,
};
use crate::core::card::{ASCII_ANM_SCRIPT_CARD_BANNER, PhotoCardInfo};
use crate::core::effect::{PhotoEffectManager, PhotoRotatingLaserSpawnArgs, PhotoStraightLaserSpawnArgs};
use crate::core::enemy::{
    ECL_SCRIPT_VARIABLE_COUNT, EclScriptState, EnemyEclContext, PHOTO_ENEMY_ATTACHED_VM_FOLLOW_RATE,
    PHOTO_ENEMY_ECL_TIMER_WORD_UNSET, PHOTO_ENEMY_NO_SUBROUTINE, PHOTO_ENEMY_POOL_CAPACITY,
    PHOTO_ENEMY_PULSE_START_SCALE, PHOTO_ENEMY_SCHEDULE_INACTIVE, PHOTO_ENEMY_TIMELINE_SLOT_COUNT,
    PHOTO_ENEMY_UPDATE_ENQUEUE_ONLY, PHOTO_ENEMY_UPDATE_RUN_LOGIC, PHOTO_ENEMY_UPDATE_TEARDOWN,
    PhotoEnemy, PhotoEnemyManager, PhotoEnemyTimeline,
};
use crate::core::front::PhotoFrontManager;
use crate::core::item::PhotoItemManager;
use crate::core::player::{
    PHOTO_AIM_RELEASE_FRAMES, PHOTO_AIM_SECTOR_ANGLE, PHOTO_CAMERA_CAPTURED,
    PHOTO_CAMERA_CHARGE_UI_BELOW_FULL, PHOTO_CAMERA_CHARGE_UI_FULL, PHOTO_CAMERA_CHARGING,
    PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS, PHOTO_CAMERA_DISABLED, PHOTO_CAMERA_INITIAL_CHARGE,
    PHOTO_CAMERA_READY_FRAMES, PHOTO_CAMERA_RECOVERING, PHOTO_CAMERA_TRACKING,
    PHOTO_CAPTURED_FRAMES, PHOTO_CHARGE_DRAIN_DELAY, PHOTO_CHARGE_DRAIN_FRAMES,
    PHOTO_PLAYER_CAMERA_TRACKING_FREE, PHOTO_PLAYER_CAMERA_TRACKING_TARGET,
    PHOTO_PLAYER_CAMERA_TRACKING_TARGET_SLOW, PHOTO_PLAYER_DEATH_GAME_SPEED,
    PHOTO_PLAYER_DEATH_TRANSITION_FRAMES, PHOTO_PLAYER_DIRECTION_DOWN,
    PHOTO_PLAYER_DIRECTION_NONE, PHOTO_PLAYER_DIRECTION_UP, PHOTO_PLAYER_ENTRY_DISTANCE,
    PHOTO_PLAYER_ENTRY_FRAMES, PHOTO_PLAYER_ENTRY_START_Y, PHOTO_PLAYER_MODE_ACTIVE,
    PHOTO_PLAYER_MODE_DEATH_TRANSITION, PHOTO_PLAYER_MODE_ENTERING,
    PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION, PHOTO_PLAYER_SCRIPT_AIM_CAMERA,
    PHOTO_PLAYER_SCRIPT_IDLE, PHOTO_PLAYER_SPRITE_AIM_POSITIVE_X, PHOTO_RECOVERY_FRAMES,
    PHOTO_SELF_SHOT_CORE_SIZE, PHOTO_SLOWMO_CHARGE, PHOTO_SLOWMO_MIN_SPEED, PHOTO_SLOWMO_MIX_COLOR,
    PHOTO_SLOWMO_TINT_BASE, PHOTO_SLOWMO_TINT_RANGE, PHOTO_TARGET_MARKER_SIZE,
    PHOTO_TRACKING_POSITION_EASE, PHOTO_TRACKING_RADIUS_LEAD,
    PHOTO_TRACKING_STILL_DISTANCE_SQUARED, PHOTO_TRACKING_TURN_EASE, PHOTO_VERDICT_FRAME,
    PHOTO_VIEWFINDER_FULL_HEIGHT, PHOTO_VIEWFINDER_FULL_WIDTH, PHOTO_VIEWFINDER_MIN_Y,
    PHOTO_VIEWFINDER_X_LIMIT, PhotoPlayer, photo_to_screen,
};
use crate::core::screen_effect::ScreenEffect;
use crate::core::sound::SoundQueue;
use crate::core::stage::PhotoStage;
use crate::core::task::{PhotoTask, ReplayMode};
use crate::core::timer::{Timer, anm_game_speed, set_anm_game_speed};
use crate::core::types::Float3;
use crate::formats::ecl::TimelineInstruction;
use crate::formats::score::{PhotoScoreBreakdown, ResultSaveData};
use crate::out::drawlist::Recorder;

// Timeline opcodes (`PhotoEnemyTimelineFormat.hpp`).
const TIMELINE_SPAWN_FIXED: i16 = 0;
const TIMELINE_SPAWN_FIXED_MIRRORED: i16 = 1;
const TIMELINE_SPAWN_IN_RANGE: i16 = 2;
const TIMELINE_SPAWN_ACROSS_PLAYFIELD: i16 = 3;
const TIMELINE_SPAWN_IN_RANGE_MIRRORED: i16 = 4;
const TIMELINE_SPAWN_ACROSS_PLAYFIELD_MIRRORED: i16 = 5;
const TIMELINE_REQUEST_ENEMY_SUBROUTINE: i16 = 8;
const TIMELINE_WAIT_FOR_ENEMY_INACTIVE: i16 = 10;
const TIMELINE_SPAWN_WITH_PARAMETERS: i16 = 11;
const TIMELINE_SPAWN_WITH_PARAMETERS_MIRRORED: i16 = 12;
const TIMELINE_SPAWN_FIXED_ALTERNATE: i16 = 15;

pub const PHOTO_FRAMES_PER_SECOND_GAME: i32 = 60;
pub const PHOTO_LIMIT_RESET_ENEMIES_FRAME: i32 = 4;
pub const PHOTO_LIMIT_CLEAR_BULLETS_FRAME: i32 = 15;
pub const PHOTO_LIMIT_FINISH_FRAME: i32 = 30;

pub struct PhotoWorld {
    pub anm: AnmManager,
    pub ascii: AsciiManager,
    pub task: PhotoTask,
    pub player: PhotoPlayer,
    pub enemies: PhotoEnemyManager,
    pub bullets: PhotoBulletManager,
    pub effects: PhotoEffectManager,
    pub items: PhotoItemManager,
    pub background: Background,
    pub stage: PhotoStage,
    pub front: PhotoFrontManager,
    pub card: Option<PhotoCardInfo>,
    pub screen_effects: Vec<ScreenEffect>,
    pub sound: SoundQueue,
    pub save_data: ResultSaveData,
    pub clear_color: u32,
    pub text_anm: Option<LoadedId>,
    pub ascii_anm: Option<LoadedId>,
    pub capture_anm: Option<LoadedId>,
    pub music_path: String,
    pub scene_index: usize,
    pub group_index: usize,
    pub best_shot_index: usize,
    pub frame_counter: u64,
    pub playfield_shake: (f32, f32),
    pub screen_effect_counter: i32,
    pub last_frame_rgba: Option<Vec<u8>>,
    pub last_frame_width: u32,
    pub last_frame_height: u32,
    pub timestamp: i32,
    pub slow_rate: f32,
    pub replay_mode: ReplayMode,
}

impl Default for PhotoWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoWorld {
    pub fn new() -> Self {
        Self {
            anm: AnmManager::new(),
            ascii: AsciiManager::new(None),
            task: PhotoTask::new(),
            player: PhotoPlayer::new(),
            enemies: PhotoEnemyManager::new(),
            bullets: PhotoBulletManager::new(),
            effects: PhotoEffectManager::new(),
            items: PhotoItemManager::new(),
            background: Background::new(None),
            stage: PhotoStage::new(),
            front: PhotoFrontManager::new(),
            card: None,
            screen_effects: Vec::new(),
            sound: SoundQueue::new(),
            save_data: ResultSaveData::default(),
            clear_color: 0,
            text_anm: None,
            ascii_anm: None,
            capture_anm: None,
            music_path: String::new(),
            scene_index: 0,
            group_index: 0,
            best_shot_index: 0,
            frame_counter: 0,
            playfield_shake: (0.0, 0.0),
            screen_effect_counter: 0,
            last_frame_rgba: None,
            last_frame_width: 0,
            last_frame_height: 0,
            timestamp: 0,
            slow_rate: 1.0,
            replay_mode: ReplayMode::Record,
        }
    }

    pub fn play_sound(&mut self, effect: i32, pan: i32) {
        self.sound.queue_effect(effect, pan);
    }

    pub fn play_sound_positioned(&mut self, effect: i32, x: f32) {
        let pan = ((x * 1000.0) / 192.0) as i32;
        self.sound.queue_effect(effect, pan);
    }

    pub fn spawn_bullet_pattern(&mut self, descriptor: &PhotoBulletSpawnDescriptor) -> bool {
        let PhotoWorld {
            bullets,
            anm,
            sound,
            player,
            task,
            ..
        } = self;
        bullets.spawn_bullet_pattern(descriptor, anm, sound, player, task)
    }

    pub fn spawn_straight_laser(&mut self, args: &PhotoStraightLaserSpawnArgs) -> u32 {
        self.effects.spawn_straight(args, &mut self.anm)
    }

    pub fn spawn_rotating_laser(&mut self, args: &PhotoRotatingLaserSpawnArgs) -> u32 {
        self.effects.spawn_rotating(args, &mut self.anm)
    }

    pub fn despawn_all_bullets_and_lasers(&mut self) {
        self.bullets.despawn_all_bullets();
        if let Some(bullet_anm) = self.bullets.bullet_anm {
            self.effects.despawn_all_lasers(&mut self.anm, bullet_anm);
        }
    }

    pub fn spawn_enemy_anm_at_world(&mut self, script: i32, pos: Float3) -> u32 {
        let Some(loaded) = self.enemies.enemy_anm else {
            return 0;
        };
        self.anm.create_vm_at_world(loaded, script, pos, 0)
    }

    pub fn spawn_death_effect_vms(&mut self, pos: Float3) {
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return;
        };
        let _ = self.anm.create_vm_at_world(bullet_anm, 0x123, pos, 0);
        for _ in 0..32 {
            let _ = self.anm.create_vm_at_world(bullet_anm, 0x122, pos, 0);
        }
    }

    pub fn spell_background_interrupt(&mut self, interrupt: i16, execute: bool) {
        let ids = [
            self.background.spell_background_base_vm,
            self.background.spell_background_overlay_vm,
        ];
        for id in ids {
            if id == 0 {
                continue;
            }
            if execute {
                self.anm.set_pending_interrupt_and_execute(id, interrupt);
            } else {
                self.anm.set_pending_interrupt(id, interrupt);
            }
        }
    }

    pub fn begin_photo_card(&mut self, encoded_text: &[u8], enemy_position: Float3) -> u32 {
        // Destroy any previous card VMs before creating the new session.
        if let Some(old) = self.card.take() {
            self.anm.mark_for_deletion(old.background_vm_id);
            self.anm.mark_for_deletion(old.text_vm_id);
        }
        let ascii_anm = self.ascii.ascii_anm;
        let text_anm = self.text_anm;
        if let (Some(ascii_anm), Some(text_anm)) = (ascii_anm, text_anm) {
            let card = PhotoCardInfo::create(
                encoded_text,
                &mut self.anm,
                ascii_anm,
                text_anm,
                self.clear_color,
            );
            self.card = Some(card);
        }
        if let Some(enemy_anm) = self.enemies.enemy_anm {
            let mut dummy = Recorder::new();
            self.background.start_spell_background(&mut self.anm, Some(enemy_anm), &mut dummy);
        }
        self.play_sound(0x0e, 0);
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return 0;
        };
        let vm_id = self.anm.create_vm_at_world(bullet_anm, 0xd2, enemy_position, 0);
        let completion = self.task.completion_timer.current;
        if let Some(vm) = self.anm.get_vm_mut(vm_id) {
            vm.counter_var[0] = completion;
        }
        vm_id
    }

    /// Returns whether an active card session was finished. A second FINISH
    /// for the same session is a no-op, matching the nulled session pointer.
    pub fn finish_photo_card(&mut self, attached_vm_id: u32) -> bool {
        let Some(card) = self.card.as_mut() else {
            return false;
        };
        if card.state != 0 {
            return false;
        }
        card.begin_finishing(&mut self.anm, &mut self.clear_color);
        self.background.stop_spell_background(&mut self.anm);
        if attached_vm_id != 0 {
            self.anm.mark_for_deletion(attached_vm_id);
        }
        true
    }

    pub fn spawn_photo_pulse(&mut self, pos: Float3) -> u32 {
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return 0;
        };
        self.anm.create_vm_at_world(bullet_anm, 0x125, pos, 0)
    }

    /// `PhotoCameraState::CountPhotoTargets(NULL, NULL)`: count boss/stage
    /// photo targets whose markers intersect the viewfinder.
    pub fn camera_count_photo_targets(&self) -> i32 {
        let mut closest = 0.0f32;
        let mut boss_rate = 0.0f32;
        self.camera_count_targets(&mut closest, &mut boss_rate)
    }

    pub fn deactivate_enemy_slot(&mut self, slot: usize) {
        if slot >= self.enemies.enemy_pool.len() {
            return;
        }
        for target in &mut self.enemies.photo_targets {
            if *target == Some(slot) {
                *target = None;
            }
        }
        for (i, target) in self.enemies.photo_targets.iter().enumerate() {
            let _ = i;
            let _ = target;
        }
        let (pulse_id, attached_id) = {
            let enemy = &self.enemies.enemy_pool[slot];
            (enemy.photo_pulse_vm_id, enemy.attached_vm_id)
        };
        if pulse_id != 0 {
            self.anm.mark_for_deletion(pulse_id);
        }
        if attached_id != 0 {
            self.anm.mark_for_deletion(attached_id);
        }
        let mut dead = PhotoEnemy::default();
        dead.control.active = false;
        self.enemies.enemy_pool[slot] = dead;
    }

    pub fn reset_non_photo_targets(&mut self) {
        for slot in 0..self.enemies.enemy_pool.len() {
            let enemy = &self.enemies.enemy_pool[slot];
            if enemy.control.active && !enemy.control.photo_target {
                self.deactivate_enemy_slot(slot);
            }
        }
    }

    pub fn reset_non_photo_targets_and_photo_target_ecls(&mut self) {
        self.reset_non_photo_targets();
        for i in 0..self.enemies.photo_targets.len() {
            let Some(slot) = self.enemies.photo_targets[i] else {
                continue;
            };
            let sub = self
                .enemies
                .enemy_pool
                .get(slot)
                .map(|e| e.ecl_subroutine_ids[31])
                .unwrap_or(-1);
            let off = if sub >= 0 {
                self.enemies
                    .ecl_file
                    .as_ref()
                    .and_then(|f| f.subroutine_offset(sub))
            } else {
                None
            };
            if let Some(enemy) = self.enemies.enemy_pool.get_mut(slot) {
                enemy.main_ecl_context.initialize_subroutine(sub, off);
            }
        }
    }

    pub fn restart_photo_target_ecls(&mut self) {
        for i in 0..self.enemies.photo_targets.len() {
            let Some(slot) = self.enemies.photo_targets[i] else {
                continue;
            };
            let sub = self
                .enemies
                .enemy_pool
                .get(slot)
                .map(|e| e.ecl_subroutine_ids[30])
                .unwrap_or(-1);
            let off = if sub >= 0 {
                self.enemies
                    .ecl_file
                    .as_ref()
                    .and_then(|f| f.subroutine_offset(sub))
            } else {
                None
            };
            if let Some(enemy) = self.enemies.enemy_pool.get_mut(slot) {
                enemy.main_ecl_context.initialize_subroutine(sub, off);
            }
        }
    }

    fn run_enemy_ecl_slot(&mut self, slot: usize) -> bool {
        if slot >= self.enemies.enemy_pool.len() {
            return false;
        }
        if !self.enemies.enemy_pool[slot].control.active {
            return false;
        }
        let photo_target = self.enemies.enemy_pool[slot].control.photo_target;
        let enemy_index = self.enemies.enemy_pool[slot].enemy_index;
        let mut placeholder = PhotoEnemy::default();
        placeholder.enemy_index = enemy_index;
        placeholder.control.photo_target = photo_target;
        placeholder.position = self.enemies.enemy_pool[slot].position;
        placeholder.world_position = self.enemies.enemy_pool[slot].world_position;
        let mut enemy = std::mem::replace(&mut self.enemies.enemy_pool[slot], placeholder);
        let ok = crate::core::ecl::run_ecl(self, &mut enemy);
        let placeholder_active = self.enemies.enemy_pool[slot].control.active;
        if ok && placeholder_active {
            self.enemies.enemy_pool[slot] = enemy;
            true
        } else {
            self.deactivate_enemy_slot(slot);
            false
        }
    }

    fn init_context_with_file(ecl_file: Option<&crate::formats::ecl::PhotoEclFile>, ctx: &mut EnemyEclContext, sub: i16) {
        if sub < 0 {
            return;
        }
        let Some(off) = ecl_file.and_then(|f| f.subroutine_offset(sub)) else {
            return;
        };
        ctx.initialize_subroutine(sub, Some(off));
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_enemy_internal(
        &mut self,
        subroutine: i32,
        position: Float3,
        life: i32,
        item_drop: i32,
        score: i32,
        mirror: bool,
        script_state: Option<EclScriptState>,
    ) -> Option<usize> {
        let slot = self
            .enemies
            .enemy_pool
            .iter()
            .position(|e| !e.control.active)?;
        let mut enemy = self.enemies.spawn_template.clone();
        enemy.enemy_index = slot as i32;
        enemy.control.active = true;
        enemy.control.mirror_movement_x = mirror;
        if life >= 0 {
            enemy.life = life;
        }
        enemy.position = position;
        enemy.pending_ecl_subroutine_index = PHOTO_ENEMY_NO_SUBROUTINE;
        enemy.photo_capture_ecl_subroutine_id = PHOTO_ENEMY_NO_SUBROUTINE;
        enemy.main_ecl_context = EnemyEclContext::default();
        {
            let f = self.enemies.ecl_file.as_ref();
            Self::init_context_with_file(f, &mut enemy.main_ecl_context, subroutine as i16);
        }
        if let Some(state) = script_state {
            enemy.main_ecl_context.script_state = state;
        }
        self.enemies.enemy_pool[slot] = enemy;
        let ok = self.run_enemy_ecl_slot(slot);
        if !ok {
            return None;
        }
        {
            let enemy = &mut self.enemies.enemy_pool[slot];
            enemy.display_color = enemy.vm.primary_color.to_argb();
            enemy.item_drop_type = i32::from(item_drop as i8);
            if score >= 0 {
                enemy.score = score;
            }
            enemy.maximum_life = enemy.life;
            enemy.phase_starting_life = enemy.maximum_life;
        }
        Some(slot)
    }

    pub fn spawn_enemy(
        &mut self,
        subroutine: i32,
        position: Float3,
        life: i32,
        item_drop: i32,
        score: i32,
        mirror: bool,
    ) -> Option<usize> {
        self.spawn_enemy_internal(subroutine, position, life, item_drop, score, mirror, None)
    }

    pub fn spawn_enemy_with_context(
        &mut self,
        subroutine: i32,
        position: Float3,
        life: i32,
        item_drop: i32,
        score: i32,
        state: EclScriptState,
    ) -> Option<usize> {
        self.spawn_enemy_internal(subroutine, position, life, item_drop, score, false, Some(state))
    }

    fn timeline_i32(&self, off: usize) -> i32 {
        self.enemies
            .ecl_file
            .as_ref()
            .and_then(|f| f.raw.get(off..off + 4))
            .and_then(|b| b.try_into().ok())
            .map(i32::from_le_bytes)
            .unwrap_or(0)
    }

    fn timeline_f32(&self, off: usize) -> f32 {
        f32::from_bits(self.timeline_i32(off) as u32)
    }

    fn run_timelines(&mut self) {
        let count = self
            .enemies
            .ecl_file
            .as_ref()
            .map(|f| f.timeline_count.max(0) as usize)
            .unwrap_or(0);
        for timeline_index in 0..count.min(self.enemies.timelines.len()) {
            if self.enemies.timelines[timeline_index].instruction_offset.is_none() {
                let offset = self
                    .enemies
                    .ecl_file
                    .as_ref()
                    .and_then(|f| f.timeline_offset(timeline_index));
                self.enemies.timelines[timeline_index].instruction_offset = offset;
            }
            loop {
                let Some(off) = self.enemies.timelines[timeline_index].instruction_offset else {
                    break;
                };
                let parsed = self
                    .enemies
                    .ecl_file
                    .as_ref()
                    .and_then(|f| TimelineInstruction::parse(&f.raw, off));
                let Some(ins) = parsed else {
                    break;
                };
                if ins.scheduled_frame < 0 {
                    break;
                }
                let timer_current = self.enemies.timelines[timeline_index].timer.current;
                if timer_current == ins.scheduled_frame {
                    let payload = off + 8;
                    match ins.opcode {
                        TIMELINE_SPAWN_FIXED
                        | TIMELINE_SPAWN_FIXED_MIRRORED
                        | TIMELINE_SPAWN_FIXED_ALTERNATE => {
                            let mirror = ins.opcode == TIMELINE_SPAWN_FIXED_MIRRORED;
                            let sub = self.timeline_i32(payload);
                            let x = self.timeline_f32(payload + 4);
                            let y = self.timeline_f32(payload + 8);
                            let life = self.timeline_i32(payload + 12);
                            let item = self.timeline_i32(payload + 16);
                            let score = self.timeline_i32(payload + 20);
                            self.spawn_enemy(sub, Float3::new(x, y, 0.0), life, item, score, mirror);
                        }
                        TIMELINE_SPAWN_WITH_PARAMETERS
                        | TIMELINE_SPAWN_WITH_PARAMETERS_MIRRORED => {
                            let mirror = ins.opcode == TIMELINE_SPAWN_WITH_PARAMETERS_MIRRORED;
                            let sub = self.timeline_i32(payload);
                            let x = self.timeline_f32(payload + 4);
                            let y = self.timeline_f32(payload + 8);
                            let life = self.timeline_i32(payload + 12);
                            let param0 = self.timeline_i32(payload + 16);
                            let param1 = self.timeline_i32(payload + 20);
                            let score = self.timeline_i32(payload + 24);
                            if let Some(slot) = self.spawn_enemy(
                                sub,
                                Float3::new(x, y, 0.0),
                                life,
                                -1,
                                score,
                                mirror,
                            ) {
                                self.enemies.enemy_pool[slot].timeline_param0 = param0;
                                self.enemies.enemy_pool[slot].timeline_param1 = param1;
                            }
                        }
                        TIMELINE_SPAWN_IN_RANGE | TIMELINE_SPAWN_IN_RANGE_MIRRORED => {
                            let mirror = ins.opcode == TIMELINE_SPAWN_IN_RANGE_MIRRORED;
                            let sub = self.timeline_i32(payload);
                            let min_x = self.timeline_f32(payload + 4);
                            let max_x = self.timeline_f32(payload + 8);
                            let y = self.timeline_f32(payload + 12);
                            let life = self.timeline_i32(payload + 16);
                            let item = self.timeline_i32(payload + 20);
                            let score = self.timeline_i32(payload + 24);
                            let x = self.world_rng_f32_range(max_x - min_x) + min_x;
                            self.spawn_enemy(sub, Float3::new(x, y, 0.0), life, item, score, mirror);
                        }
                        TIMELINE_SPAWN_ACROSS_PLAYFIELD
                        | TIMELINE_SPAWN_ACROSS_PLAYFIELD_MIRRORED => {
                            let mirror = ins.opcode == TIMELINE_SPAWN_ACROSS_PLAYFIELD_MIRRORED;
                            let sub = self.timeline_i32(payload);
                            let y = self.timeline_f32(payload + 4);
                            let life = self.timeline_i32(payload + 8);
                            let item = self.timeline_i32(payload + 12);
                            let score = self.timeline_i32(payload + 16);
                            let x = self.world_rng_f32() * crate::core::player::PLAYFIELD_WIDTH;
                            self.spawn_enemy(sub, Float3::new(x, y, 0.0), life, item, score, mirror);
                        }
                        TIMELINE_REQUEST_ENEMY_SUBROUTINE => {
                            let enemy_slot = self.timeline_i32(payload);
                            let subroutine = self.timeline_i32(payload + 4);
                            if enemy_slot >= 0
                                && (enemy_slot as usize) < PHOTO_ENEMY_TIMELINE_SLOT_COUNT
                                && let Some(Some(target)) =
                                    self.enemies.timeline_enemy_slots.get(enemy_slot as usize).copied()
                            {
                                if let Some(enemy) = self.enemies.enemy_pool.get_mut(target) {
                                    enemy.pending_ecl_subroutine_index = subroutine as i16;
                                }
                            }
                        }
                        TIMELINE_WAIT_FOR_ENEMY_INACTIVE => {
                            let enemy_slot = self.timeline_i32(payload);
                            let active = enemy_slot >= 0
                                && (enemy_slot as usize) < PHOTO_ENEMY_TIMELINE_SLOT_COUNT
                                && self
                                    .enemies
                                    .timeline_enemy_slots
                                    .get(enemy_slot as usize)
                                    .and_then(|s| *s)
                                    .and_then(|idx| self.enemies.enemy_pool.get(idx))
                                    .is_some_and(|e| e.control.active);
                            if active {
                                self.enemies.timelines[timeline_index].timer.decrement(1);
                                break;
                            }
                        }
                        _ => {}
                    }
                } else if timer_current < ins.scheduled_frame {
                    break;
                }
                self.enemies.timelines[timeline_index].instruction_offset = ins.next();
            }
            self.enemies.timelines[timeline_index].timer.tick();
        }
    }

    fn world_rng_f32(&mut self) -> f32 {
        self.anm.rng.next_f32()
    }

    fn world_rng_f32_range(&mut self, range: f32) -> f32 {
        self.anm.rng.next_f32_in_range(range)
    }

    fn update_scheduled_ecl_calls_for(&mut self, slot: usize) {
        let photo_index = self.player.camera.photo_index;
        let mut triggers = Vec::new();
        {
            let enemy = &self.enemies.enemy_pool[slot];
            for s in 0..enemy.ecl_schedule.photo_indices.len() {
                if enemy.ecl_schedule.photo_indices[s] < 0 {
                    continue;
                }
                if photo_index >= enemy.ecl_schedule.photo_indices[s] {
                    triggers.push((s, enemy.ecl_schedule.subroutine_words[s] as i16));
                }
            }
        }
        if triggers.is_empty() {
            return;
        }
        for (s, sub) in triggers {
            let off = if sub >= 0 {
                self.enemies
                    .ecl_file
                    .as_ref()
                    .and_then(|f| f.subroutine_offset(sub))
            } else {
                None
            };
            let template_descriptor = self.enemies.spawn_template.bullet_spawn_descriptor.clone();
            let enemy = &mut self.enemies.enemy_pool[slot];
            enemy.ecl_schedule.photo_indices[s] = PHOTO_ENEMY_SCHEDULE_INACTIVE;
            enemy.child_ecl_blocks.fill(None);
            enemy.bullet_spawn_descriptor = template_descriptor;
            enemy.shoot_interval_frames = 0;
            enemy.main_ecl_context.initialize_subroutine(sub, off);
        }
    }

    fn update_enemies(&mut self) {
        self.run_timelines();
        self.enemies.active_enemy_count = 0;
        for group in &mut self.enemies.draw_groups {
            group.clear();
        }
        for slot in 0..self.enemies.enemy_pool.len() {
            let active = self.enemies.enemy_pool[slot].control.active;
            if !active {
                continue;
            }
            let lifecycle = self.enemies.enemy_pool[slot].control.lifecycle_state;
            if lifecycle != PHOTO_ENEMY_UPDATE_RUN_LOGIC {
                if lifecycle >= PHOTO_ENEMY_UPDATE_TEARDOWN {
                    self.deactivate_enemy_slot(slot);
                    continue;
                }
                self.enemies.enemy_pool[slot].control.lifecycle_state = lifecycle + 1;
                self.enqueue_enemy_draw(slot);
                self.enemies.active_enemy_count += 1;
                let enemy = &mut self.enemies.enemy_pool[slot];
                enemy.state_timer.tick();
                enemy.ecl_timer.tick();
                continue;
            }
            self.enemies.enemy_pool[slot].update_photo_marker_pulse();
            self.update_scheduled_ecl_calls_for(slot);
            if !self.run_enemy_ecl_slot(slot) {
                continue;
            }
            let enemy_pos = self.enemies.enemy_pool[slot].position;
            {
                let enemy = &mut self.enemies.enemy_pool[slot];
                enemy.integrate_movement();
                enemy.clamp_position();
            }
            // Attached VM follows the enemy using world-to-screen coordinates.
            let attached_id = self.enemies.enemy_pool[slot].attached_vm_id;
            if attached_id != 0 && !self.enemies.enemy_pool[slot].secondary_control.freeze_attached_vm {
                let current = self
                    .anm
                    .get_vm_mut(attached_id)
                    .map(|vm| vm.position_offset);
                if let Some(world_position) = current {
                    let screen = photo_to_screen(enemy_pos);
                    let target = screen
                        .sub(world_position)
                        .scale(PHOTO_ENEMY_ATTACHED_VM_FOLLOW_RATE)
                        .add(world_position);
                    self.anm.set_position(attached_id, target);
                }
            }
            // Pulse effect VM.
            let pulse_id = self.enemies.enemy_pool[slot].photo_pulse_vm_id;
            let pulse_timer = self.enemies.enemy_pool[slot].photo_pulse_timer.current;
            if pulse_timer > 0 {
                self.enemies.enemy_pool[slot].photo_pulse_timer.decrement(1);
            }
            if pulse_id != 0 {
                let timer_now = self.enemies.enemy_pool[slot].photo_pulse_timer.current;
                if timer_now > 0 {
                    let duration = self.enemies.enemy_pool[slot].photo_pulse_duration_timer.current;
                    let scale = if duration != 0 {
                        timer_now as f32 / duration as f32 * PHOTO_ENEMY_PULSE_START_SCALE
                    } else {
                        0.0
                    };
                    let screen = photo_to_screen(self.enemies.enemy_pool[slot].position);
                    if let Some(vm) = self.anm.get_vm_mut(pulse_id) {
                        vm.position_offset = screen;
                        vm.scale_y = scale;
                        vm.scale_x = scale;
                    }
                } else {
                    self.anm.mark_for_deletion(pulse_id);
                    self.enemies.enemy_pool[slot].photo_pulse_vm_id = 0;
                }
            }
            // Target marker VM.
            let show_marker = self.enemies.enemy_pool[slot].secondary_control.show_photo_marker
                && self.enemies.enemy_pool[slot].control.photo_target;
            let marker_id = self.enemies.enemy_pool[slot].photo_marker_vm_id;
            if show_marker {
                if marker_id == 0 {
                    if let Some(bullet_anm) = self.bullets.bullet_anm {
                        let world_pos = self.enemies.enemy_pool[slot].world_position;
                        let id = self.anm.create_vm_at_world(bullet_anm, 0x127, world_pos, 0);
                        self.enemies.enemy_pool[slot].photo_marker_vm_id = id;
                    }
                } else {
                    let screen = photo_to_screen(self.enemies.enemy_pool[slot].position);
                    if let Some(vm) = self.anm.get_vm_mut(marker_id) {
                        vm.position_offset = screen;
                    }
                }
            } else if marker_id != 0 {
                self.anm.mark_for_deletion(marker_id);
                self.enemies.enemy_pool[slot].photo_marker_vm_id = 0;
            }
            // Offscreen retirement.
            if !self.enemies.enemy_pool[slot].control.skip_offscreen_check {
                let enemy = &self.enemies.enemy_pool[slot];
                let (sprite_w, sprite_h) = if let Some(sprite) = enemy.vm.loaded_sprite.as_ref() {
                    (sprite.width * enemy.vm.scale_x, sprite.height * enemy.vm.scale_y)
                } else {
                    (0.0, 0.0)
                };
                let p = enemy.position;
                let outside = sprite_w + p.x <= -crate::core::player::PLAYFIELD_HALF_WIDTH
                    || p.x - sprite_w >= crate::core::player::PLAYFIELD_HALF_WIDTH
                    || sprite_h + p.y <= 0.0
                    || p.y - sprite_h >= crate::core::player::PLAYFIELD_HEIGHT;
                if outside {
                    if enemy.control.has_entered_playfield {
                        self.deactivate_enemy_slot(slot);
                        continue;
                    }
                } else {
                    self.enemies.enemy_pool[slot].control.has_entered_playfield = true;
                }
            }
            // Player collision with enemy body.
            if self.enemies.enemy_pool[slot].control.collidable {
                let pos = self.enemies.enemy_pool[slot].position;
                let size = self.enemies.enemy_pool[slot].collision_size;
                let bullet_anm = self.bullets.bullet_anm;
                if let Some(bullet_anm) = bullet_anm {
                    let task = self.task.clone();
                    let PhotoWorld {
                        player,
                        anm,
                        sound,
                        ..
                    } = self;
                    player.check_bullet_collision(pos, size, anm, bullet_anm, sound, &task);
                }
            }
            // Execute the enemy animation VM.
            {
                let mut vm = std::mem::take(&mut self.enemies.enemy_pool[slot].vm);
                self.anm.execute_standalone_vm(&mut vm);
                self.enemies.enemy_pool[slot].vm = vm;
            }
            self.enqueue_enemy_draw(slot);
            self.enemies.active_enemy_count += 1;
            {
                let enemy = &mut self.enemies.enemy_pool[slot];
                enemy.state_timer.tick();
                enemy.ecl_timer.tick();
            }
        }
    }

    fn enqueue_enemy_draw(&mut self, slot: usize) {
        if self.enemies.enemy_pool[slot].control.hidden_from_draw_groups {
            return;
        }
        let group = self.enemies.enemy_pool[slot].draw_group as usize;
        let group = group.min(self.enemies.draw_groups.len().saturating_sub(1));
        if let Some(list) = self.enemies.draw_groups.get_mut(group) {
            list.push(slot);
        }
    }

    fn update_player(&mut self, input: &crate::core::input::InputBinding) {
        let mode = self.player.mode;
        match mode {
            PHOTO_PLAYER_MODE_ENTERING => {
                let t = self.player.completion_timer.current as f32;
                self.player.player_position.y =
                    -PHOTO_PLAYER_ENTRY_DISTANCE * t / PHOTO_PLAYER_ENTRY_FRAMES as f32
                        + PHOTO_PLAYER_ENTRY_START_Y;
                if self.player.completion_timer.current >= PHOTO_PLAYER_ENTRY_FRAMES {
                    self.player.mode = PHOTO_PLAYER_MODE_ACTIVE;
                    self.player.completion_timer = Timer::new();
                    self.update_player_active(input);
                }
            }
            PHOTO_PLAYER_MODE_ACTIVE => self.update_player_active(input),
            PHOTO_PLAYER_MODE_DEATH_TRANSITION => {
                if self.player.completion_timer.current >= PHOTO_PLAYER_DEATH_TRANSITION_FRAMES {
                    self.task.player_death_transition_complete = true;
                    set_anm_game_speed(1.0);
                }
            }
            PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION => {
                match self.player.completion_timer.current {
                    PHOTO_LIMIT_RESET_ENEMIES_FRAME => {
                        self.reset_non_photo_targets_and_photo_target_ecls();
                    }
                    PHOTO_LIMIT_CLEAR_BULLETS_FRAME => {
                        self.despawn_all_bullets_and_lasers();
                    }
                    PHOTO_LIMIT_FINISH_FRAME => {
                        self.task.photo_limit_transition_complete = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.player.movement_scale = 1.0;
        {
            let PhotoWorld { player, anm, .. } = self;
            anm.execute_standalone_vm(&mut player.effect_vm);
        }
        self.player.completion_timer.tick();
        let _ = input;
    }

    fn update_player_active(&mut self, input: &crate::core::input::InputBinding) {
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return;
        };
        {
            let PhotoWorld { player, anm, .. } = self;
            player.update_main_state(input, anm, bullet_anm);
        }
        self.update_photo_camera(input);
    }

    fn camera_update_charge(&mut self, input: &crate::core::input::InputBinding) -> bool {
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return false;
        };
        let PhotoWorld {
            player,
            anm,
            sound,
            task,
            ..
        } = self;
        let pos = player.player_position;
        player
            .camera
            .update_charge(input, anm, bullet_anm, pos, sound, task);
        true
    }

    fn camera_count_targets(&self, closest_distance: &mut f32, boss_rate: &mut f32) -> i32 {
        let camera = &self.player.camera;
        let mut nearest = 999.0f32 * 999.0f32;
        let mut highest = 0.0f32;
        let mut count = 0;
        for slot in 0..self.enemies.photo_targets.len() {
            let Some(index) = self.enemies.photo_targets[slot] else {
                continue;
            };
            let Some(enemy) = self.enemies.enemy_pool.get(index) else {
                continue;
            };
            if !enemy.control.active
                || enemy.control.hidden_from_draw_groups
                || enemy.control.excluded_from_photo_target_checks
                || enemy.secondary_control.show_photo_marker
            {
                continue;
            }
            let ep = enemy.position;
            if ep.x + PHOTO_TARGET_MARKER_SIZE <= -crate::core::player::PLAYFIELD_HALF_WIDTH
                || ep.x - PHOTO_TARGET_MARKER_SIZE >= crate::core::player::PLAYFIELD_HALF_WIDTH
                || ep.y + PHOTO_TARGET_MARKER_SIZE <= 0.0
                || ep.y - PHOTO_TARGET_MARKER_SIZE >= crate::core::player::PLAYFIELD_HEIGHT
            {
                continue;
            }
            let vp = camera.viewfinder_position;
            let vs = camera.viewfinder_size;
            let half_w = PHOTO_TARGET_MARKER_SIZE * 0.5;
            if ep.x - half_w < vp.x - vs.x * 0.5
                || ep.x + half_w > vp.x + vs.x * 0.5
                || ep.y - half_w < vp.y - vs.y * 0.5
                || ep.y + half_w > vp.y + vs.y * 0.5
            {
                continue;
            }
            let value = ((ep.x - vp.x) * (ep.x - vp.x) + (ep.y - vp.y) * (ep.y - vp.y)).sqrt();
            if value < nearest {
                nearest = value;
            }
            if enemy.has_active_photo_pulse() {
                let numerator = enemy.photo_pulse_timer.subframe;
                let denominator = enemy.photo_pulse_duration_timer.subframe;
                let rate = if denominator != 0.0 {
                    numerator / denominator
                } else {
                    0.0
                };
                if rate > highest {
                    highest = rate;
                }
            }
            count += 1;
        }
        *closest_distance = nearest;
        *boss_rate = highest;
        count
    }

    fn set_photo_vm_color(&mut self, id: u32, r: u8, g: u8, b: u8) {
        if let Some(vm) = self.anm.get_vm_mut(id) {
            vm.primary_color.r = r;
            vm.primary_color.g = g;
            vm.primary_color.b = b;
        }
    }

    fn camera_begin_capture(&mut self) {
        let Some(photo_anm) = self.stage.anm else {
            return;
        };
        let task = self.task.clone();
        let PhotoWorld {
            player,
            anm,
            sound,
            ..
        } = self;
        player
            .camera
            .begin_capture(anm, photo_anm, sound, &task);
    }

    fn calculate_photo_score(
        &mut self,
        captured: &[usize],
        nearby_count: i32,
        runtime_targets: i32,
        stage_targets: i32,
    ) -> PhotoScoreBreakdown {
        let mut closest = 999.0f32 * 999.0f32;
        let mut boss_rate = 0.0f32;
        let target_count = self.camera_count_targets(&mut closest, &mut boss_rate);
        let scoring = target_count != 0;
        self.player.camera.scoring_target_photographed = scoring;

        let mut score_data = PhotoScoreBreakdown::default();
        score_data.nearby_target_count = nearby_count;
        let mut score = 0i32;
        score_data.captured_bullet_count = captured.len() as i32;
        for &idx in captured {
            let Some(b) = self.bullets.bullets.get(idx) else {
                continue;
            };
            let width = b.vm.loaded_sprite.as_ref().map_or(0.0, |s| s.width);
            let mut reward = if width <= 8.0 {
                10
            } else if width <= 16.0 {
                20
            } else if width <= 32.0 {
                40
            } else if width <= 64.0 {
                150
            } else {
                0
            };
            if b.speed >= 6.0 {
                reward *= 4;
            } else if b.speed >= 2.0 {
                reward += (reward as f32 * (b.speed - 2.0) * 4.0 / 4.0) as i32;
            }
            reward -= reward % 10;
            score += reward;
        }
        score += runtime_targets * 170;
        score += stage_targets * 10;
        score_data.base_score = score;

        let enemy_multiplier = if closest >= 96.0 {
            1.2
        } else if closest <= 8.0 {
            2.0
        } else {
            2.0 - ((closest - 8.0) / (96.0 - 8.0)) * 0.8
        };
        score_data.enemy_distance_multiplier = enemy_multiplier;
        let boss_multiplier = if boss_rate >= 0.8 {
            1.5
        } else {
            boss_rate * 0.3 / 0.8 + 1.2
        };
        score_data.boss_rate_multiplier = boss_multiplier;

        let mut flags = 0u32;
        let vp = self.player.camera.viewfinder_position;
        let vs = self.player.camera.viewfinder_size;
        let pc = self.player.player_position;
        let core = PHOTO_SELF_SHOT_CORE_SIZE * 0.5;
        let vf_hw = vs.x * 0.5;
        let vf_hh = vs.y * 0.5;
        let self_shot = pc.x - core >= vp.x - vf_hw
            && pc.x + core <= vp.x + vf_hw
            && pc.y - core >= vp.y - vf_hh
            && pc.y + core <= vp.y + vf_hh;
        if scoring {
            flags |= PhotoScoreBreakdown::ENEMY_PHOTOGRAPHED;
            if captured.is_empty() {
                flags |= PhotoScoreBreakdown::NO_BULLETS;
                score += 100;
            }
        }
        if self_shot {
            flags |= PhotoScoreBreakdown::SELF_PHOTOGRAPHED;
            if !scoring && captured.is_empty() {
                flags |= PhotoScoreBreakdown::NO_BULLETS;
                score += 100;
            }
        }
        if !scoring && !self_shot && captured.is_empty() {
            flags |= PhotoScoreBreakdown::EMPTY;
        }
        if nearby_count > 2 {
            score_data.nearby_target_bonus = if nearby_count >= 20 {
                20 * 100
            } else {
                nearby_count * 100
            };
            flags |= PhotoScoreBreakdown::NEARBY_BONUS;
        }
        if boss_rate > 0.0 {
            flags |= PhotoScoreBreakdown::BOSS_RATE_APPLIED;
        }

        let mut counts = [0i32; 7];
        for &idx in captured {
            let Some(b) = self.bullets.bullets.get(idx) else {
                continue;
            };
            if b.bullet_type > 11 {
                continue;
            }
            let group = match b.color {
                1..=2 => Some(0),
                3..=4 => Some(1),
                5..=6 => Some(2),
                7..=8 => Some(3),
                9..=11 => Some(4),
                12..=13 => Some(5),
                14 => Some(6),
                _ => None,
            };
            if let Some(g) = group {
                counts[g] += 1;
            }
        }
        let color_flags = [
            PhotoScoreBreakdown::RED,
            PhotoScoreBreakdown::PURPLE,
            PhotoScoreBreakdown::BLUE,
            PhotoScoreBreakdown::CYAN,
            PhotoScoreBreakdown::GREEN,
            PhotoScoreBreakdown::YELLOW,
            PhotoScoreBreakdown::ORANGE,
        ];
        for (g, bit) in color_flags.iter().enumerate() {
            if counts[g] >= 100 {
                flags |= bit;
                score += 300;
            }
        }
        let colorful_groups = counts.iter().filter(|&&c| c >= 20).count();
        if colorful_groups >= 3 {
            flags |= PhotoScoreBreakdown::COLORFUL;
            score += 900;
        }
        let rainbow_groups = counts.iter().filter(|&&c| c >= 1).count();
        if rainbow_groups >= 7 {
            flags |= PhotoScoreBreakdown::RAINBOW;
            score += 2100;
        }
        if (flags & PhotoScoreBreakdown::ENEMY_PHOTOGRAPHED) != 0
            && (flags & PhotoScoreBreakdown::SELF_PHOTOGRAPHED) != 0
        {
            flags |= PhotoScoreBreakdown::TWO_SHOT;
            score = (score as f32 * enemy_multiplier * 1.5 * 1.2) as i32;
        } else if (flags & PhotoScoreBreakdown::ENEMY_PHOTOGRAPHED) != 0 {
            score = (score as f32 * enemy_multiplier) as i32;
        } else if (flags & PhotoScoreBreakdown::SELF_PHOTOGRAPHED) != 0 {
            score = (score as f32 * 1.2) as i32;
        }
        if (flags & PhotoScoreBreakdown::BOSS_RATE_APPLIED) != 0 {
            score = (score as f32 * boss_multiplier) as i32;
        }
        score = (score as f32 * self.stage.score_multiplier) as i32;
        score_data.flag_bits = flags;
        score_data.final_score = score - score % 10;
        score_data
    }

    fn camera_take_photo(&mut self) {
        for id in self.player.camera.vm_ids[2..=6].iter().copied() {
            self.anm.mark_for_deletion(id);
        }
        let vp = self.player.camera.viewfinder_position;
        let vs = self.player.camera.viewfinder_size;
        let mut nearby = self
            .bullets
            .count_nearby_targets(self.player.player_position, 22.0);
        nearby += self
            .effects
            .count_nearby_targets(self.player.player_position, 22.0);
        let captured = {
            let task = self.task.clone();
            let PhotoWorld {
                bullets, sound, ..
            } = self;
            bullets.capture_photo_targets(vp, vs, sound, &task)
        };
        let enemy_targets = {
            let mut item_spawns = Vec::new();
            let count = self.enemies.count_photo_targets(vp, vs, &mut item_spawns);
            let PhotoWorld { items, anm, .. } = self;
            for (pos, color) in item_spawns {
                let _ = items.spawn(pos, color, anm);
            }
            count
        };
        let effect_targets = self.effects.count_photo_targets(vp, vs, 1).count;
        let score_data = self.calculate_photo_score(
            &captured,
            nearby,
            enemy_targets,
            effect_targets,
        );
        let scoring = self.player.camera.scoring_target_photographed;
        let slot = if scoring {
            let s = self.player.camera.photo_index.max(0) as usize;
            self.player.camera.photo_index += 1;
            s.min(crate::core::stage::PHOTO_STAGE_CAPTURE_SLOT_COUNT - 1)
        } else {
            crate::core::stage::PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT
        };
        {
            let PhotoWorld {
                stage,
                anm,
                task,
                player,
                ..
            } = self;
            let _ = stage.save_photo(
                anm,
                task,
                player,
                slot,
                vp,
                vs.x as i32,
                vs.y as i32,
                score_data.final_score,
                &score_data,
            );
        }
        if let Some(card) = self.card.as_ref() {
            let comment = &mut self.stage.slots[slot].comment;
            comment.fill(0);
            let n = comment.len().min(card.text.len());
            comment[..n].copy_from_slice(&card.text[..n]);
        }
        self.player.camera.photos_taken += 1;
        self.player.camera.charge -= 1.0;
        if self.player.camera.charge <= 0.0 {
            self.player.camera.charge = 0.0;
        }
        if self.player.camera.photo_index >= self.player.camera.photo_limit
            && self.player.camera.photo_limit > 0
        {
            self.player.camera.charge = 0.0;
            self.player.camera.mode = PHOTO_CAMERA_DISABLED;
            self.player.mode = PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION;
            self.player.completion_timer = Timer::new();
            self.player.completion_timer.initialize();
        } else {
            self.player.camera.mode = PHOTO_CAMERA_CAPTURED;
        }
        set_anm_game_speed(1.0);
        self.player.camera.mode_timer.initialize();
        self.sound.queue_stop(0x2c); // SOUND_CAMERA_FOCUS
        if !self.task.photo_sound_suppressed {
            self.play_sound(0x29, 0);
        }
    }

    fn camera_cancel_capture(&mut self) {
        for id in self.player.camera.vm_ids[2..=6].iter().copied() {
            self.anm.mark_for_deletion(id);
        }
        let zero = PhotoScoreBreakdown::default();
        let PhotoWorld {
            stage,
            anm,
            task,
            player,
            ..
        } = self;
        let vp = player.camera.viewfinder_position;
        let _ = stage.save_photo(
            anm,
            task,
            player,
            crate::core::stage::PHOTO_STAGE_UNNUMBERED_CAPTURE_SLOT,
            vp,
            0,
            0,
            0,
            &zero,
        );
        self.player.camera.charge = PHOTO_CAMERA_INITIAL_CHARGE;
        set_anm_game_speed(1.0);
        self.player.camera.mode_timer.initialize();
        self.player.camera.scoring_target_photographed = false;
        self.player.camera.mode = PHOTO_CAMERA_CAPTURED;
        self.player.camera.mode_timer.initialize();
        self.sound.queue_stop(0x2c); // SOUND_CAMERA_FOCUS
    }

    fn camera_active_block(&mut self) {
        let Some(photo_anm) = self.stage.anm else {
            return;
        };
        // Aim sprite selection from the player toward the viewfinder.
        let viewfinder_pos = self.player.camera.viewfinder_position;
        let mut target_angle = self.player.angle_to_point(viewfinder_pos);
        target_angle += PHOTO_AIM_SECTOR_ANGLE * 0.5;
        if target_angle < 0.0 {
            target_angle += crate::core::fmath::TWO_PI;
        }
        let sector = (target_angle / PHOTO_AIM_SECTOR_ANGLE) as i32;
        if let Some(effect_anm) = self.player.effect_anm {
            let PhotoWorld { player, anm, .. } = self;
            anm.start_loaded_script_ref(
                &mut player.effect_vm,
                effect_anm,
                PHOTO_PLAYER_SCRIPT_AIM_CAMERA,
            );
            let _ = anm.set_sprite(
                &mut player.effect_vm,
                sector + PHOTO_PLAYER_SPRITE_AIM_POSITIVE_X,
            );
        }
        let mut closest = 999.0f32 * 999.0f32;
        let mut boss = 0.0f32;
        let has_target = self.camera_count_targets(&mut closest, &mut boss) != 0;
        let target_sound_played = self.player.camera.target_sound_played;
        let target_frame_active = self.player.camera.target_frame_active;
        if has_target {
            if !target_sound_played {
                if !self.task.photo_sound_suppressed {
                    self.play_sound(0x2e, 0);
                }
                self.player.camera.target_sound_played = true;
            }
            if !target_frame_active {
                let frame = self.player.camera.vm_ids[0];
                self.set_photo_vm_color(frame, 0xff, 0x20, 0x20);
                for i in 2..=6 {
                    let id = self.player.camera.vm_ids[i];
                    self.anm.set_pending_interrupt(id, 2);
                }
                self.player.camera.target_frame_active = true;
            }
        } else {
            self.player.camera.target_sound_played = false;
            if target_frame_active {
                let frame = self.player.camera.vm_ids[0];
                self.set_photo_vm_color(frame, 0xff, 0xff, 0xff);
                for i in 2..=6 {
                    let id = self.player.camera.vm_ids[i];
                    self.anm.set_pending_interrupt(id, 3);
                }
                self.player.camera.target_frame_active = false;
            }
        }
        {
            let PhotoWorld {
                background,
                anm,
                player,
                ..
            } = self;
            let pos = player.camera.viewfinder_position;
            let size = player.camera.viewfinder_size;
            background.set_photo_area(pos, size, anm);
        }
        let charge = self.player.camera.charge;
        if charge >= PHOTO_SLOWMO_CHARGE {
            set_anm_game_speed(PHOTO_SLOWMO_MIN_SPEED);
            self.background.photo_color = PHOTO_SLOWMO_MIX_COLOR;
        } else {
            let slow_rate = (PHOTO_SLOWMO_CHARGE - charge) / PHOTO_SLOWMO_CHARGE;
            set_anm_game_speed(slow_rate * (1.0 - PHOTO_SLOWMO_MIN_SPEED) + PHOTO_SLOWMO_MIN_SPEED);
            let tint = ((PHOTO_SLOWMO_TINT_RANGE * slow_rate) as u8).wrapping_add(PHOTO_SLOWMO_TINT_BASE);
            self.background.photo_color =
                0x6000_0000 | (u32::from(tint) << 16) | (u32::from(tint) << 8) | u32::from(tint);
        }
        let _ = photo_anm;
    }


    /// Charge UI and capture-request half of `UpdatePhotoCamera` after
    /// `UpdateCharge`; shared with the recovering-mode `goto updateCharge`.
    fn camera_tracking_charge_tail(
        &mut self,
        input: &crate::core::input::InputBinding,
        photo_anm: LoadedId,
    ) -> bool {
        // Charge state UI.
        if self.player.camera.camera_age_timer.current >= PHOTO_CAMERA_READY_FRAMES {
            if self.player.camera.charge >= 1.0 {
                if i32::from(self.player.camera.charge_ui_state) != PHOTO_CAMERA_CHARGE_UI_FULL {
                    if !self.task.photo_sound_suppressed {
                        self.play_sound(0x2b, 0);
                    }
                    if self.player.camera.vm_ids[10] != 0 {
                        let id = self.player.camera.vm_ids[10];
                        self.anm.mark_for_deletion(id);
                        self.player.camera.vm_ids[10] = 0;
                    }
                    if self.player.camera.vm_ids[9] == 0 {
                        let id = self.anm.create_vm_variant0(photo_anm, 0x1f, 0);
                        self.player.camera.vm_ids[9] = id;
                    }
                    for i in 0..=1 {
                        let id = self.player.camera.vm_ids[i];
                        self.anm.set_pending_interrupt(id, 2);
                    }
                    self.player.camera.charge_ui_state = PHOTO_CAMERA_CHARGE_UI_FULL as u8;
                    for vm in self.player.camera.viewfinder_vms.iter_mut() {
                        vm.pending_interrupt = 2;
                    }
                }
                self.player.camera.viewfinder_size = Float3::new(
                    PHOTO_VIEWFINDER_FULL_WIDTH,
                    PHOTO_VIEWFINDER_FULL_HEIGHT,
                    0.0,
                );
                let mut c = 0.0f32;
                let mut b = 0.0f32;
                let has = self.camera_count_targets(&mut c, &mut b) != 0;
                let frame = self.player.camera.vm_ids[0];
                if has {
                    self.set_photo_vm_color(frame, 0xff, 0x20, 0x20);
                } else {
                    self.set_photo_vm_color(frame, 0xff, 0xff, 0xff);
                }
            } else if i32::from(self.player.camera.charge_ui_state)
                != PHOTO_CAMERA_CHARGE_UI_BELOW_FULL
            {
                if self.player.camera.vm_ids[9] != 0 {
                    let id = self.player.camera.vm_ids[9];
                    self.anm.mark_for_deletion(id);
                    self.player.camera.vm_ids[9] = 0;
                }
                if self.player.camera.vm_ids[10] == 0 {
                    let id = self.anm.create_vm_variant0(photo_anm, 0x20, 0);
                    self.player.camera.vm_ids[10] = id;
                }
                for i in 0..=1 {
                    let id = self.player.camera.vm_ids[i];
                    self.anm.set_pending_interrupt(id, 3);
                }
                self.player.camera.charge_ui_state = PHOTO_CAMERA_CHARGE_UI_BELOW_FULL as u8;
                for vm in self.player.camera.viewfinder_vms.iter_mut() {
                    vm.pending_interrupt = 3;
                }
                let frame = self.player.camera.vm_ids[0];
                self.set_photo_vm_color(frame, 0xff, 0xff, 0xff);
            }
        }
        let cur = input.current;
        if input.pressed & crate::core::input::PHOTO != 0 {
            self.player.camera.capture_requested = 1;
        } else if cur & crate::core::input::PHOTO == 0 {
            self.player.camera.capture_requested = 0;
        } else if cur & (crate::core::input::PHOTO | crate::core::input::AIM)
            == (crate::core::input::PHOTO | crate::core::input::AIM)
        {
            self.player.camera.capture_requested = 1;
        }
        if !self.player.camera.focused
            && self.player.camera.charge >= 1.0
            && input.current & crate::core::input::PHOTO != 0
            && input.current & crate::core::input::AIM == 0
            && self.player.camera.capture_requested != 0
            && (self.player.camera.aim_released_frames > PHOTO_AIM_RELEASE_FRAMES
                || input.pressed & crate::core::input::PHOTO != 0)
        {
            self.camera_begin_capture();
            self.player.camera.target_frame_active = true;
            return true;
        }
        false
    }

    fn update_photo_camera(&mut self, input: &crate::core::input::InputBinding) {
        let Some(photo_anm) = self.stage.anm else {
            return;
        };
        let Some(bullet_anm) = self.bullets.bullet_anm else {
            return;
        };
        let mode = self.player.camera.mode;
        let mut run_active = false;
        match mode {
            PHOTO_CAMERA_TRACKING => {
                if !self.player.camera.focused {
                    let target0 = self
                        .enemies
                        .photo_targets
                        .first()
                        .and_then(|t| *t)
                        .and_then(|idx| self.enemies.enemy_pool.get(idx).filter(|e| e.control.active))
                        .map(|e| e.position);
                    if let Some(target_pos) = target0 {
                        let tracking_mode = self.player.camera_tracking_mode;
                        if tracking_mode == PHOTO_PLAYER_CAMERA_TRACKING_TARGET_SLOW {
                            self.player.camera.tracking_radius = PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS;
                        } else if tracking_mode == PHOTO_PLAYER_CAMERA_TRACKING_TARGET {
                            let player_distance = {
                                let p = self.player.player_position;
                                let v = self.player.camera.viewfinder_position;
                                ((p.x - v.x) * (p.x - v.x) + (p.y - v.y) * (p.y - v.y)).sqrt()
                            };
                            let boss_distance = {
                                let p = self.player.player_position;
                                ((target_pos.x - p.x) * (target_pos.x - p.x)
                                    + (target_pos.y - p.y) * (target_pos.y - p.y))
                                    .sqrt()
                            };
                            if player_distance < PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS {
                                self.player.camera.tracking_radius = PHOTO_CAMERA_DEFAULT_TRACKING_RADIUS;
                            } else if player_distance < boss_distance {
                                self.player.camera.tracking_radius =
                                    player_distance + PHOTO_TRACKING_RADIUS_LEAD;
                            } else if player_distance > boss_distance {
                                self.player.camera.tracking_radius =
                                    player_distance - PHOTO_TRACKING_RADIUS_LEAD;
                            }
                            if self.player.camera.tracking_radius >= 88.0 {
                                self.player.camera.tracking_radius = 88.0;
                            }
                        } else if self.player.camera.tracking_radius >= 48.0 {
                            self.player.camera.tracking_radius -= 1.0;
                        } else if self.player.camera.tracking_radius >= 44.0 {
                            self.player.camera.tracking_radius += 1.0;
                        }
                        if tracking_mode != PHOTO_PLAYER_CAMERA_TRACKING_FREE {
                            let mut dir = target_pos.sub(self.player.player_position);
                            let len = dir.length();
                            if len > 0.0 {
                                dir = dir.scale(1.0 / len);
                            }
                            let mut goal = dir.scale(self.player.camera.tracking_radius);
                            goal = self.player.player_position.add(goal);
                            self.player.camera.tracking_goal = goal;
                        } else {
                            let player_delta = self
                                .player
                                .player_position
                                .sub(self.player.camera.previous_tracking_origin);
                            let target_angle = if player_delta.x * player_delta.x
                                + player_delta.y * player_delta.y
                                < PHOTO_TRACKING_STILL_DISTANCE_SQUARED
                            {
                                self.player.angle_to_point(target_pos)
                            } else {
                                crate::core::fmath::atan2_f(player_delta.y, player_delta.x)
                            };
                            let angle_delta = crate::core::fmath::add_normalize_angle(
                                target_angle - self.player.camera.tracking_angle,
                                0.0,
                            );
                            self.player.camera.tracking_angle += angle_delta * PHOTO_TRACKING_TURN_EASE;
                            let mut goal = Float3::ZERO;
                            goal.from_angle_magnitude(
                                self.player.camera.tracking_angle,
                                self.player.camera.tracking_radius,
                            );
                            self.player.camera.tracking_goal =
                                self.player.player_position.add(goal);
                        }
                        self.player.camera.previous_tracking_origin = self.player.player_position;
                    } else {
                        let mut goal = self.player.player_position;
                        goal.y -= 64.0;
                        self.player.camera.tracking_goal = goal;
                    }
                    let goal = self.player.camera.tracking_goal;
                    let cur = self.player.camera.viewfinder_position;
                    let eased = goal.sub(cur).scale(PHOTO_TRACKING_POSITION_EASE).add(cur);
                    self.player.camera.viewfinder_position = eased;
                    if self.player.camera_tracking_mode != PHOTO_PLAYER_CAMERA_TRACKING_FREE {
                        let delta = eased.sub(self.player.player_position);
                        self.player.camera.tracking_angle =
                            crate::core::fmath::atan2_f(delta.y, delta.x);
                    }
                } else {
                    let goal = self.player.player_position;
                    self.player.camera.tracking_goal = goal;
                    let cur = self.player.camera.viewfinder_position;
                    self.player.camera.viewfinder_position =
                        goal.sub(cur).scale(PHOTO_TRACKING_POSITION_EASE).add(cur);
                }
                {
                    let v = &mut self.player.camera.viewfinder_position;
                    v.x = v.x.clamp(-PHOTO_VIEWFINDER_X_LIMIT, PHOTO_VIEWFINDER_X_LIMIT);
                    v.y = v.y.clamp(PHOTO_VIEWFINDER_MIN_Y, crate::core::player::PHOTO_VIEWFINDER_MAX_Y);
                }
                self.camera_update_charge(input);
                if self.camera_tracking_charge_tail(input, photo_anm) {
                    run_active = true;
                }
            }
            PHOTO_CAMERA_CHARGING => {
                {
                    let PhotoWorld { player, anm, .. } = self;
                    player.camera.update_viewfinder(input, anm);
                }
                if input.current & crate::core::input::PHOTO == 0 {
                    self.camera_take_photo();
                } else {
                    if self.player.camera.mode_timer.current >= PHOTO_CHARGE_DRAIN_DELAY {
                        self.player.camera.charge -= 1.0 / PHOTO_CHARGE_DRAIN_FRAMES as f32;
                    }
                    if self.player.camera.charge <= 0.0 {
                        self.camera_cancel_capture();
                    } else {
                        if self.task.photo_sound_suppressed {
                            self.sound.queue_stop(0x2c); // SOUND_CAMERA_FOCUS
                        }
                        run_active = true;
                    }
                }
            }
            PHOTO_CAMERA_CAPTURED => {
                let mt = self.player.camera.mode_timer;
                if mt.current != mt.previous && mt.current == PHOTO_VERDICT_FRAME {
                    if matches!(self.player.movement_state, PHOTO_PLAYER_DIRECTION_NONE | PHOTO_PLAYER_DIRECTION_UP | PHOTO_PLAYER_DIRECTION_DOWN)
                    {
                        if let Some(effect_anm) = self.player.effect_anm {
                            let PhotoWorld { player, anm, .. } = self;
                            anm.initialize_vm_ref(
                                &mut player.effect_vm,
                                effect_anm,
                                PHOTO_PLAYER_SCRIPT_IDLE,
                            );
                        }
                    }
                    if self.player.camera.scoring_target_photographed {
                        if !self.task.photo_sound_suppressed {
                            let x = self.player.camera.viewfinder_position.x;
                            self.play_sound_positioned(0x21, x);
                        }
                        let screen = photo_to_screen(self.player.player_position);
                        if let Some(id) = Some(self.anm.create_vm_variant0(photo_anm, 0x21, 0)) {
                            self.anm.set_position(id, screen);
                        }
                    } else {
                        if !self.task.photo_sound_suppressed {
                            let x = self.player.camera.viewfinder_position.x;
                            self.play_sound_positioned(0x25, x);
                        }
                        let screen = photo_to_screen(self.player.player_position);
                        let id = self.anm.create_vm_variant0(photo_anm, 0x22, 0);
                        self.anm.set_position(id, screen);
                    }
                }
                if self.player.camera.mode_timer.current >= PHOTO_CAPTURED_FRAMES {
                    self.player.camera.mode = PHOTO_CAMERA_RECOVERING;
                    self.player.camera.mode_timer.initialize();
                }
            }
            PHOTO_CAMERA_RECOVERING => {
                if self.player.camera.mode_timer.current >= PHOTO_RECOVERY_FRAMES {
                    self.player.camera.mode = PHOTO_CAMERA_TRACKING;
                }
                self.camera_update_charge(input);
                if self.camera_tracking_charge_tail(input, photo_anm) {
                    run_active = true;
                }
            }
            _ => {
                self.player.camera.charge = 0.0;
                if self.player.camera.vm_ids[0] != 0 {
                    let id0 = self.player.camera.vm_ids[0];
                    let id1 = self.player.camera.vm_ids[1];
                    self.anm.set_pending_interrupt(id0, 1);
                    self.anm.set_pending_interrupt(id1, 1);
                    self.player.camera.vm_ids[0] = 0;
                    self.player.camera.vm_ids[1] = 0;
                }
            }
        }
        if run_active {
            self.camera_active_block();
        }
        // finish label.
        let screen = photo_to_screen(self.player.camera.viewfinder_position);
        for id in [
            self.player.camera.vm_ids[0],
            self.player.camera.vm_ids[1],
            self.player.camera.vm_ids[9],
            self.player.camera.vm_ids[10],
        ] {
            if id != 0 {
                self.anm.set_position(id, screen);
            }
        }
        if self.stage.first_capture_frame {
            for id in [
                self.player.camera.vm_ids[0],
                self.player.camera.vm_ids[1],
                self.player.camera.vm_ids[9],
                self.player.camera.vm_ids[10],
            ] {
                if id != 0 {
                    self.anm.set_pending_interrupt(id, 5);
                }
            }
        }
        for vm in &mut self.player.camera.viewfinder_vms {
            vm.position_offset = screen;
        }
        let charge_display = (self.player.camera.charge * 100.0) as i32;
        let glyph_values = [
            if charge_display / 100 != 0 {
                Some(charge_display / 100)
            } else {
                None
            },
            if charge_display / 10 != 0 {
                Some((charge_display / 10) % 10)
            } else {
                None
            },
            Some(charge_display % 10),
        ];
        let PhotoWorld { player, anm, .. } = self;
        for (i, digit) in glyph_values.into_iter().enumerate() {
            if let Some(digit) = digit {
                let _ = anm.set_sprite(
                    &mut player.camera.viewfinder_vms[i],
                    crate::core::player::PHOTO_ANM_SPRITE_DIGIT_ZERO + digit,
                );
                player.camera.viewfinder_vms[i].set_flag(F_DRAW_ENABLED, true);
            } else {
                player.camera.viewfinder_vms[i].set_flag(F_DRAW_ENABLED, false);
            }
        }
        // The suffix glyph is drawn without re-setting its sprite.
        player.camera.viewfinder_vms[crate::core::player::PHOTO_CAMERA_GLYPH_SUFFIX]
            .set_flag(F_DRAW_ENABLED, true);
        for vm in &mut player.camera.viewfinder_vms {
            anm.execute_standalone_vm(vm);
        }
        self.player.camera.mode_timer.tick();
        self.player.camera.camera_age_timer.tick();
        let _ = bullet_anm;
    }

    /// Advances the gameplay one 60 Hz frame (`PhotoGameTask::Update` and the
    /// gameplay chain callbacks). Returns the timeout warning kind if any.
    pub fn update(
        &mut self,
        input: &crate::core::input::InputBinding,
        rec: &mut Recorder,
    ) -> Option<bool> {
        // Chain calc priority 2: screen effects advance before the task and
        // gameplay subsystems, so effects registered this frame tick next frame.
        let screen_task = self.task.clone();
        let mut shake = (0.0f32, 0.0f32);
        for effect in &mut self.screen_effects {
            let rng = &mut self.anm.rng;
            effect.update(rng, &screen_task, &mut shake, self.screen_effect_counter);
        }
        self.screen_effects.retain(|e| !e.done);
        self.playfield_shake = shake;
        let completion_before = self.task.completion_timer.current;
        let warning = self.task.update(input, false);
        if completion_before > 0 && self.task.completion_timer.current <= 0 {
            self.restart_photo_target_ecls();
        }
        if self.task.gameplay_load_failed {
            return warning;
        }
        if self.task.gameplay_load_active {
            self.frame_counter = self.frame_counter.wrapping_add(1);
            return warning;
        }
        // PhotoGameTask::Update executes scripts for captured-photo VMs when
        // the last-photo transition completes, then returns BREAK before the
        // stage/ANM/background/player/enemy callbacks.
        if self.task.result_screen_active
            || self.task.player_death_transition_complete
            || self.task.photo_limit_transition_complete
        {
            if self.task.photo_limit_transition_complete {
                let limit = self
                    .player
                    .camera
                    .get_photo_limit()
                    .clamp(0, self.stage.captured_photo_vms.len() as i32)
                    as usize;
                for index in 0..limit {
                    let id = self.stage.captured_photo_vms[index];
                    if id != 0 {
                        self.anm.execute_script_by_id(id);
                    }
                }
            }
            return warning;
        }
        let _ = PHOTO_CAMERA_DISABLED;
        let _ = PHOTO_PLAYER_DEATH_GAME_SPEED;
        let _ = PHOTO_ENEMY_ECL_TIMER_WORD_UNSET;
        let _ = PHOTO_ENEMY_SCHEDULE_INACTIVE;
        let _ = PHOTO_ENEMY_TIMELINE_SLOT_COUNT;
        let _ = PHOTO_ENEMY_UPDATE_ENQUEUE_ONLY;
        let _ = PHOTO_ENEMY_POOL_CAPACITY;
        let _ = ECL_SCRIPT_VARIABLE_COUNT;
        let _ = ASCII_ANM_SCRIPT_CARD_BANNER;
        let _ = PHOTO_BULLET_STATE_INACTIVE;
        let _ = PHOTO_BULLET_TRANSFORM_PLAY_SPAWN_SOUND;
        let _ = F_DRAW_ENABLED;
        let _ = self.timeline_i32(0);
        let _ = self.timeline_f32(0);
        let _ = self.enemies.timelines.len();
        let _ = std::mem::size_of::<PhotoEnemyTimeline>();
        let _ = std::mem::size_of::<PhotoCardInfo>();
        let _ = self.screen_effect_counter;
        let _ = self.music_path.is_empty();
        let _ = self.replay_mode;

        // PhotoStage update (capture pipeline).
        {
            let mut new_effects = Vec::new();
            let scene_local = crate::core::scene::SCENE_DEFINITIONS
                .get(self.scene_index)
                .map(|s| s.scene)
                .unwrap_or(0);
            let PhotoWorld {
                stage,
                anm,
                task,
                player,
                save_data,
                last_frame_rgba,
                last_frame_width,
                last_frame_height,
                timestamp,
                slow_rate,
                group_index,
                best_shot_index,
                screen_effects,
                ..
            } = self;
            let group = *group_index;
            let scene = scene_local;
            let best = *best_shot_index;
            let mode = task.replay_mode;
            let ts = *timestamp;
            let sr = *slow_rate;
            let w = *last_frame_width;
            let h = *last_frame_height;
            stage.update(
                anm,
                rec,
                task,
                player,
                save_data,
                group,
                scene,
                best,
                mode,
                last_frame_rgba.as_deref(),
                w,
                h,
                ts,
                sr,
                &mut new_effects,
            );
            screen_effects.extend(new_effects);
        }
        if self.stage.clear_bullets_requested {
            self.stage.clear_bullets_requested = false;
            let bullet_anm = self.bullets.bullet_anm;
            if let Some(bullet_anm) = bullet_anm {
                let spawned = {
                    let PhotoWorld { effects, anm, .. } = self;
                    effects.check_collision_stored(anm, bullet_anm)
                };
                for (pos, color) in spawned.item_spawns {
                    let _ = self.items.spawn(pos, color, &mut self.anm);
                }
                let items = {
                    let PhotoWorld {
                        bullets, anm, ..
                    } = self;
                    bullets.clear_captured_bullets(anm, bullet_anm)
                };
                for (pos, color) in items {
                    let _ = self.items.spawn(pos, color, &mut self.anm);
                }
            }
        }
        if self.stage.check_effects_requested {
            self.stage.check_effects_requested = false;
        }
        if self.stage.flash_requested {
            self.stage.flash_requested = false;
        }

        // Chain calc priority 9: execute manager-owned ANM scripts after the
        // stage pipeline and before background/player/enemy updates.
        // AnmManager::UpdateVms freezes non-bypass scripts during capture
        // transitions while still placing them in draw layers.
        self.anm.suppress_vm_update = self.task.capture_active
            || self.task.captured_photo_active
            || self.task.photo_transition_active;
        self.anm.update_primary();
        self.anm.update_secondary();

        if !self.task.capture_active
            && !self.task.captured_photo_active
            && !self.task.photo_transition_active
        {
            let task = self.task.clone();
            self.background.update(&mut self.anm, &task);
        }
        let frozen = self.task.capture_active || self.task.captured_photo_active;
        if !frozen {
            if self.task.photo_transition_active {
                // PhotoPlayer::OnUpdate keeps only the pressed-shot latch.
                if input.pressed & crate::core::input::PHOTO != 0 {
                    self.player.camera.capture_requested = 1;
                }
            } else {
                self.update_player(input);
            }
        }
        if !self.task.capture_active && !self.task.captured_photo_active {
            self.update_enemies();
        }
        if !self.task.capture_active {
            let task = self.task.clone();
            let bullet_anm = self.bullets.bullet_anm;
            if let Some(bullet_anm) = bullet_anm {
                let saved_speed = anm_game_speed();
                if self.task.captured_photo_active {
                    set_anm_game_speed(0.0);
                }
                if !self.task.photo_transition_active {
                    let follow_target = self
                        .enemies
                        .photo_targets
                        .first()
                        .and_then(|target| *target)
                        .and_then(|index| self.enemies.enemy_pool.get(index))
                        .filter(|enemy| enemy.control.active)
                        .map(|enemy| enemy.position);
                    self.effects.follow_photo_target(follow_target);
                    let PhotoWorld {
                        effects,
                        anm,
                        player,
                        sound,
                        ..
                    } = self;
                    effects.update(anm, bullet_anm, player, sound, &task);
                }
                set_anm_game_speed(saved_speed);
            }
        }
        if !self.task.capture_active {
            let task = self.task.clone();
            let PhotoWorld {
                bullets,
                anm,
                sound,
                player,
                ..
            } = self;
            bullets.update(anm, sound, player, &task);
        }
        if !self.task.capture_active && !self.task.photo_transition_active {
            let task = self.task.clone();
            let PhotoWorld {
                items,
                anm,
                player,
                sound,
                ..
            } = self;
            items.update(anm, player, sound, &task);
        }
        if !self.task.gameplay_load_active && !self.task.photo_transition_active {
            if let Some(card) = self.card.as_mut() {
                let task = self.task.clone();
                let first_capture_frame = self.stage.first_capture_frame;
                let PhotoWorld {
                    anm,
                    player,
                    clear_color,
                    ..
                } = self;
                card.update(anm, &task, player, clear_color, first_capture_frame);
                if card.state == 1 && card.timer.current > 40 {
                    self.card = None;
                }
            }
        }
        {
            let task = self.task.clone();
            let PhotoWorld {
                front, anm, player, ..
            } = self;
            front.update(anm, &task, player);
        }
        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.timestamp = self.timestamp.wrapping_add(1);
        warning
    }

    /// Reference gameplay draw-chain order with ANM layers interleaved
    /// between subsystems, playfield shake active through layer 6, HUD ASCII
    /// at its high-priority slot and screen effects last.
    pub fn draw_playing_world(&mut self, rec: &mut Recorder) {
        self.anm.screen_shake_x = self.playfield_shake.0;
        self.anm.screen_shake_y = self.playfield_shake.1;
        // Gameplay draw priorities 4..21 use the playfield viewport; D3D clips
        // them to its rect until layers 7/8 install the full-window viewport.
        rec.set_scissor(Some(crate::out::drawlist::Rect::PLAYFIELD));
        // Background high priority (chain draw priority 4).
        {
            let task = self.task.clone();
            let PhotoWorld {
                background,
                anm,
                ..
            } = self;
            background.publish_camera(anm, false);
            background.draw_high_prio(anm, rec, &task);
        }
        // ANM layer 0 (priority 5).
        self.anm.draw_layer(0, rec);
        // Background low priority (priority 6): photo area masks.
        {
            let task = self.task.clone();
            let PhotoWorld {
                background, anm, ..
            } = self;
            background.draw_low_prio(anm, rec, &task);
        }
        // ANM layers 1-3 (priorities 7-9).
        self.anm.draw_layer(1, rec);
        self.anm.draw_layer(2, rec);
        self.anm.draw_layer(3, rec);
        // Enemies (priority 10).
        {
            let PhotoWorld {
                enemies, anm, ..
            } = self;
            for group in &enemies.draw_groups {
                for &slot in group {
                    if let Some(enemy) = enemies.enemy_pool.get(slot) {
                        let mut vm = enemy.vm.clone();
                        vm.position_offset = photo_to_screen(enemy.position);
                        anm.draw_external_vm(&mut vm, rec);
                    }
                }
            }
        }
        // Player (priority 11).
        {
            let PhotoWorld { player, anm, .. } = self;
            player.draw_player(anm, rec);
        }
        // ANM layer 4 (priority 12).
        self.anm.draw_layer(4, rec);
        // Photo effects/lasers (priority 13).
        {
            let PhotoWorld { effects, anm, .. } = self;
            effects.draw(anm, rec);
        }
        // Bullets (priority 14).
        {
            let PhotoWorld { bullets, anm, .. } = self;
            bullets.draw(anm, rec);
        }
        // ANM layer 5 (priority 15).
        self.anm.draw_layer(5, rec);
        // Items (priority 16).
        {
            let PhotoWorld { items, anm, .. } = self;
            items.draw(anm, rec);
        }
        // ANM layer 6 (priority 17) clears the playfield shake.
        self.anm.draw_layer(6, rec);
        // Camera viewfinder (priority 18).
        {
            let task = self.task.clone();
            let PhotoWorld { player, anm, .. } = self;
            player.camera.draw(anm, rec, &task);
        }
        // Photo card draw callback is a no-op.
        // Front countdown (priority 20).
        {
            let task = self.task.clone();
            let first_capture_frame = self.stage.first_capture_frame;
            let PhotoWorld {
                front, anm, ..
            } = self;
            front.draw(anm, rec, &task, first_capture_frame);
        }
        // ASCII high priority: HUD strings (priority 21).
        {
            let PhotoWorld { ascii, anm, .. } = self;
            ascii.draw_gui_strings_queue(anm, rec);
        }
        // ANM layers 7-8 (priorities 24-25): full-window viewport.
        rec.set_scissor(None);
        self.anm.draw_layer(7, rec);
        self.anm.draw_layer(8, rec);
        // Photo stage overlay and score display (priority 26).
        {
            let task = self.task.clone();
            let saved_best_score = self
                .save_data
                .score_entries
                .get(self.best_shot_index)
                .map_or(0, |entry| entry.score_breakdown.final_score);
            let PhotoWorld { stage, anm, .. } = self;
            stage.draw(anm, rec, &task, saved_best_score);
        }
        // ASCII low priority strings (priority 28).
        {
            let PhotoWorld { ascii, anm, .. } = self;
            ascii.draw_strings_queue(anm, rec);
        }
        // Screen effects (priority 29).
        let mut effects: Vec<&ScreenEffect> = self.screen_effects.iter().collect();
        effects.sort_by_key(|effect| effect.draw_priority);
        for effect in effects {
            effect.draw(rec);
        }
        let _ = self.clear_color;
    }

    pub fn draw_world(&mut self, rec: &mut Recorder) {
        rec.set_scissor(Some(crate::out::drawlist::Rect::PLAYFIELD));
        // Background high priority.
        {
            let task = self.task.clone();
            let PhotoWorld {
                background,
                anm,
                ..
            } = self;
            background.publish_camera(anm, false);
            background.draw_high_prio(anm, rec, &task);
        }
        // Enemies.
        {
            let PhotoWorld {
                enemies, anm, ..
            } = self;
            for group in &enemies.draw_groups {
                for &slot in group {
                    if let Some(enemy) = enemies.enemy_pool.get(slot) {
                        let mut vm = enemy.vm.clone();
                        vm.position_offset = photo_to_screen(enemy.position);
                        anm.draw_external_vm(&mut vm, rec);
                    }
                }
            }
        }
        // Lasers.
        {
            let PhotoWorld { effects, anm, .. } = self;
            effects.draw(anm, rec);
        }
        // Bullets.
        {
            let PhotoWorld { bullets, anm, .. } = self;
            bullets.draw(anm, rec);
        }
        // Items.
        {
            let PhotoWorld { items, anm, .. } = self;
            items.draw(anm, rec);
        }
        // Background low priority.
        {
            let task = self.task.clone();
            let PhotoWorld {
                background, anm, ..
            } = self;
            background.draw_low_prio(anm, rec, &task);
        }
        // Player and camera.
        {
            let task = self.task.clone();
            let PhotoWorld {
                player, anm, ..
            } = self;
            player.draw_player(anm, rec);
            player.camera.draw(anm, rec, &task);
        }
        // Photo stage overlay and score display (full-window viewport).
        rec.set_scissor(None);
        {
            let task = self.task.clone();
            let saved_best_score = self
                .save_data
                .score_entries
                .get(self.best_shot_index)
                .map_or(0, |entry| entry.score_breakdown.final_score);
            let PhotoWorld { stage, anm, .. } = self;
            stage.draw(anm, rec, &task, saved_best_score);
        }
        // Front countdown.
        {
            let task = self.task.clone();
            let first_capture_frame = self.stage.first_capture_frame;
            let PhotoWorld {
                front, anm, ..
            } = self;
            front.draw(anm, rec, &task, first_capture_frame);
        }
        // Screen effects (shutter pulse, fades and shakes).
        let mut effects: Vec<&ScreenEffect> = self.screen_effects.iter().collect();
        effects.sort_by_key(|effect| effect.draw_priority);
        for effect in effects {
            effect.draw(rec);
        }
        let _ = self.clear_color;
    }
}
