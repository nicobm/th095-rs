//! `PhotoItemManager.cpp`: 150-slot charge items that home toward Aya and
//! refill the camera charge when collected.

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::player::{PhotoPlayer, photo_to_screen};
use crate::core::sound::SoundQueue;
use crate::core::task::PhotoTask;
use crate::core::timer::Timer;
use crate::core::types::Float3;
use crate::out::drawlist::Recorder;

pub const PHOTO_ITEM_CAPACITY: usize = 150;
pub const BULLET_ANM_SCRIPT_CHARGE_ITEM: i32 = 0x120;
pub const PHOTO_ITEM_LAUNCH_DELAY_FRAMES: i32 = 4;
pub const PHOTO_ITEM_HOMING_START_FRAME: i32 = 20;
pub const PHOTO_ITEM_CHARGE_PER_PHOTO: f32 = 0.0002;
pub const PHOTO_ITEM_CHARGE_BASE: f32 = 0.0016;
pub const PHOTO_ITEM_CHARGE_UNSCORED: f32 = 0.004;
pub const PHOTO_ITEM_HOMING_ACCELERATION: f32 = 0.1;
pub const PHOTO_ITEM_MAXIMUM_HOMING_SPEED: f32 = 8.0;
pub const PHOTO_ITEM_LAUNCH_SPREAD_X: f32 = 1.0;
pub const PHOTO_ITEM_LAUNCH_SPEED_RANGE_Y: f32 = 2.0;
pub const PHOTO_ITEM_LAUNCH_SPEED_Y: f32 = 2.0;
pub const SOUND_ITEM: i32 = 0x14;

#[derive(Clone, Debug)]
pub struct PhotoChargeItem {
    pub vm: AnmVm,
    pub position: Float3,
    pub velocity: Float3,
    pub homing_speed: f32,
    pub timer: Timer,
    pub active: bool,
}

impl Default for PhotoChargeItem {
    fn default() -> Self {
        Self {
            vm: AnmVm::default(),
            position: Float3::ZERO,
            velocity: Float3::ZERO,
            homing_speed: 0.0,
            timer: Timer::new(),
            active: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PhotoItemManager {
    pub items: Vec<PhotoChargeItem>,
    pub bullet_anm: Option<LoadedId>,
}

impl Default for PhotoItemManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoItemManager {
    pub fn new() -> Self {
        Self {
            items: vec![PhotoChargeItem::default(); PHOTO_ITEM_CAPACITY],
            bullet_anm: None,
        }
    }

    pub fn initialize(&mut self, bullet_anm: LoadedId) {
        self.bullet_anm = Some(bullet_anm);
    }

    pub fn spawn(
        &mut self,
        position: Float3,
        color: u32,
        anm: &mut AnmManager,
    ) -> bool {
        let Some(bullet_anm) = self.bullet_anm else {
            return false;
        };
        for item in &mut self.items {
            if item.active {
                continue;
            }
            item.active = true;
            item.position = position;
            item.velocity = Float3::new(
                anm.rng.next_f32_signed() * PHOTO_ITEM_LAUNCH_SPREAD_X,
                anm.rng.next_f32() * PHOTO_ITEM_LAUNCH_SPEED_RANGE_Y + PHOTO_ITEM_LAUNCH_SPEED_Y,
                0.0,
            );
            item.timer.initialize();
            item.homing_speed = 0.0;
            item.vm = AnmVm::default();
            item.vm.initialize();
            anm.initialize_vm_ref(&mut item.vm, bullet_anm, BULLET_ANM_SCRIPT_CHARGE_ITEM);
            item.vm.primary_color = crate::core::types::Color::from_argb(color);
            return true;
        }
        false
    }

    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        player: &mut PhotoPlayer,
        sound: &mut SoundQueue,
        task: &PhotoTask,
    ) {
        for item in &mut self.items {
            if !item.active {
                continue;
            }
            let timer_current = item.timer.current;
            if timer_current < PHOTO_ITEM_LAUNCH_DELAY_FRAMES {
                item.timer.tick();
                continue;
            }
            if timer_current < PHOTO_ITEM_HOMING_START_FRAME {
                let factor = (PHOTO_ITEM_HOMING_START_FRAME - timer_current) as f32
                    / PHOTO_ITEM_HOMING_START_FRAME as f32;
                item.position = item.position.add(item.velocity.scale(factor));
            } else {
                let to_player = player.player_position.sub(item.position);
                let len = to_player.length();
                item.velocity = if len > 0.0 {
                    to_player.scale(item.homing_speed / len)
                } else {
                    Float3::ZERO
                };
                item.position = item.position.add(item.velocity);
                if item.homing_speed < PHOTO_ITEM_MAXIMUM_HOMING_SPEED {
                    item.homing_speed += PHOTO_ITEM_HOMING_ACCELERATION;
                }
            }
            let p = item.position;
            if p.x >= player.photo_target_bounds_min.x
                && p.y >= player.photo_target_bounds_min.y
                && p.x <= player.photo_target_bounds_max.x
                && p.y <= player.photo_target_bounds_max.y
            {
                item.active = false;
                if player.camera.scoring_target_photographed {
                    player.camera.charge += player.camera.photo_index as f32 * PHOTO_ITEM_CHARGE_PER_PHOTO
                        + PHOTO_ITEM_CHARGE_BASE;
                } else {
                    player.camera.charge += PHOTO_ITEM_CHARGE_UNSCORED;
                }
                if player.camera.charge > 1.0 {
                    player.camera.charge = 1.0;
                }
                if !task.photo_sound_suppressed {
                    let pan = (p.x * 1000.0 / 192.0) as i32;
                    sound.queue_effect(SOUND_ITEM, pan);
                }
                continue;
            }
            anm.execute_standalone_vm(&mut item.vm);
            item.timer.tick();
        }
    }

    pub fn draw(&self, anm: &mut AnmManager, rec: &mut Recorder) {
        for item in &self.items {
            if !item.active || item.timer.current < PHOTO_ITEM_LAUNCH_DELAY_FRAMES {
                continue;
            }
            let mut vm = item.vm.clone();
            vm.position_offset = photo_to_screen(item.position);
            anm.draw_external_vm(&mut vm, rec);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawned_item_homes_and_refills_charge_on_pickup() {
        let mut anm = AnmManager::default();
        let mut items = PhotoItemManager::new();
        items.bullet_anm = Some(0);
        assert!(items.spawn(Float3::new(10.0, 20.0, 0.0), 0xffff_ffff, &mut anm));
        assert!(items.items[0].active);
        assert!(items.items[0].velocity.x.abs() <= PHOTO_ITEM_LAUNCH_SPREAD_X);
        assert!(items.items[0].velocity.y >= PHOTO_ITEM_LAUNCH_SPEED_Y);
        assert!(items.items[0].velocity.y <= PHOTO_ITEM_LAUNCH_SPEED_Y + PHOTO_ITEM_LAUNCH_SPEED_RANGE_Y);

        let mut player = PhotoPlayer::new();
        let pos = items.items[0].position;
        player.player_position = pos;
        player.photo_target_bounds_min = pos;
        player.photo_target_bounds_max = pos;
        player.camera.charge = 0.5;
        player.camera.scoring_target_photographed = true;
        player.camera.photo_index = 3;
        items.items[0].timer.set_current(PHOTO_ITEM_HOMING_START_FRAME);
        let task = PhotoTask::new();
        let mut sound = SoundQueue::new();
        items.update(&mut anm, &mut player, &mut sound, &task);
        assert!(!items.items[0].active);
        let expected = 0.5 + 3.0 * PHOTO_ITEM_CHARGE_PER_PHOTO + PHOTO_ITEM_CHARGE_BASE;
        assert!((player.camera.charge - expected).abs() < 1e-5);

        player.camera.charge = 0.5;
        player.camera.scoring_target_photographed = false;
        assert!(items.spawn(pos, 0xffff_0000, &mut anm));
        let idx = items.items.iter().position(|i| i.active).expect("active item");
        items.items[idx].timer.set_current(PHOTO_ITEM_HOMING_START_FRAME);
        items.update(&mut anm, &mut player, &mut sound, &task);
        assert!((player.camera.charge - (0.5 + PHOTO_ITEM_CHARGE_UNSCORED)).abs() < 1e-6);
    }
}
