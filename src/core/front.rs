//! `PhotoFront.cpp`: front.anm frame pieces, music title, demo badge and the
//! six-digit scene countdown timer.

use crate::core::anm::{AnmManager, AnmVm, LoadedId};
use crate::core::player::PhotoPlayer;
use crate::core::task::PhotoTask;
use crate::out::drawlist::Recorder;

pub const PHOTO_FRONT_TIMER_VM_COUNT: usize = 6;
pub const PHOTO_FRONT_TIMER_HUNDREDS: usize = 0;
pub const PHOTO_FRONT_TIMER_TENS: usize = 1;
pub const PHOTO_FRONT_TIMER_ONES: usize = 2;
pub const PHOTO_FRONT_TIMER_POINT: usize = 3;
pub const PHOTO_FRONT_TIMER_TENTHS: usize = 4;
pub const PHOTO_FRONT_TIMER_HUNDREDTHS: usize = 5;

pub const PHOTO_FRONT_SCRIPT_FRAME_LEFT: i32 = 0;
pub const PHOTO_FRONT_SCRIPT_FRAME_RIGHT: i32 = 1;
pub const PHOTO_FRONT_SCRIPT_FRAME_TOP: i32 = 2;
pub const PHOTO_FRONT_SCRIPT_FRAME_BOTTOM: i32 = 3;
pub const PHOTO_FRONT_SCRIPT_TIMER_HUNDREDS: i32 = 4;
pub const PHOTO_FRONT_SCRIPT_TIMER_TENS: i32 = 5;
pub const PHOTO_FRONT_SCRIPT_TIMER_ONES: i32 = 6;
pub const PHOTO_FRONT_SCRIPT_TIMER_POINT: i32 = 7;
pub const PHOTO_FRONT_SCRIPT_TIMER_TENTHS: i32 = 8;
pub const PHOTO_FRONT_SCRIPT_TIMER_HUNDREDTHS: i32 = 9;
pub const PHOTO_FRONT_SCRIPT_CAPTURED_STAR: i32 = 10;
pub const PHOTO_FRONT_SCRIPT_CAPTURE_STAR_GLINT: i32 = 11;
pub const PHOTO_FRONT_SCRIPT_EMPTY_STAR: i32 = 12;
pub const PHOTO_FRONT_SCRIPT_MUSIC_TITLE_BASE: i32 = 13;
pub const PHOTO_FRONT_SCRIPT_DEMO_PLAY: i32 = 18;
pub const PHOTO_FRONT_SPRITE_TIMER_ZERO: i32 = 4;
pub const PHOTO_FRONT_FRAME_RESTART: i16 = 2;
pub const PHOTO_FRONT_STAR_FADE_OUT: i16 = 1;

pub const PHOTO_FRONT_FRAMES_PER_SECOND: i32 = 60;
pub const PHOTO_FRONT_TIMER_DISPLAY_LIMIT: i32 = 999;
pub const PHOTO_FRONT_FRACTION_DISPLAY_LIMIT: i32 = 99;
pub const PHOTO_FRONT_LAST_WARNING_SECONDS: i32 = 5;
pub const PHOTO_FRONT_FIRST_WARNING_SECONDS: i32 = 10;
pub const PHOTO_FRONT_TIMER_ALPHA_OPAQUE: u8 = 0xff;
pub const PHOTO_FRONT_TIMER_ALPHA_FADED: u8 = 0x40;
pub const PHOTO_FRONT_FADE_BAND_SHIFT: u32 = 6;
pub const PHOTO_FRONT_FADED_Y: f32 = 64.0;
pub const PHOTO_FRONT_OPAQUE_Y: f32 = 128.0;
pub const PHOTO_FRONT_TIMER_TEN_SECOND_INTERRUPT: i16 = 7;
pub const PHOTO_FRONT_TIMER_FIVE_SECOND_INTERRUPT: i16 = 8;

pub const ANM_DRAW_LAYER_FIRST_FULL_WINDOW: u32 = 7;

#[derive(Clone, Debug)]
pub struct PhotoFrontManager {
    pub timer_vms: [AnmVm; PHOTO_FRONT_TIMER_VM_COUNT],
    pub front_anm: Option<LoadedId>,
    pub frame_vm_ids: [u32; 4],
    pub title_vm_id: u32,
    pub demo_vm_id: u32,
}

impl Default for PhotoFrontManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PhotoFrontManager {
    pub fn new() -> Self {
        Self {
            timer_vms: std::array::from_fn(|_| AnmVm::default()),
            front_anm: None,
            frame_vm_ids: [0; 4],
            title_vm_id: 0,
            demo_vm_id: 0,
        }
    }

    pub fn initialize(
        &mut self,
        anm: &mut AnmManager,
        front_anm: LoadedId,
        front_script_index: i32,
        result_restart: bool,
        replay_from_archive: bool,
    ) {
        self.front_anm = Some(front_anm);
        self.frame_vm_ids = [
            anm.create_vm_variant0(front_anm, PHOTO_FRONT_SCRIPT_FRAME_LEFT, ANM_DRAW_LAYER_FIRST_FULL_WINDOW),
            anm.create_vm_variant0(front_anm, PHOTO_FRONT_SCRIPT_FRAME_RIGHT, ANM_DRAW_LAYER_FIRST_FULL_WINDOW),
            anm.create_vm_variant0(front_anm, PHOTO_FRONT_SCRIPT_FRAME_TOP, ANM_DRAW_LAYER_FIRST_FULL_WINDOW),
            anm.create_vm_variant0(front_anm, PHOTO_FRONT_SCRIPT_FRAME_BOTTOM, ANM_DRAW_LAYER_FIRST_FULL_WINDOW),
        ];
        if result_restart {
            for id in self.frame_vm_ids {
                anm.set_pending_interrupt(id, PHOTO_FRONT_FRAME_RESTART);
            }
        } else {
            self.title_vm_id = anm.create_vm_variant0(
                front_anm,
                front_script_index + PHOTO_FRONT_SCRIPT_MUSIC_TITLE_BASE,
                ANM_DRAW_LAYER_FIRST_FULL_WINDOW,
            );
        }
        if replay_from_archive {
            self.demo_vm_id = anm.create_vm_variant0(
                front_anm,
                PHOTO_FRONT_SCRIPT_DEMO_PLAY,
                ANM_DRAW_LAYER_FIRST_FULL_WINDOW,
            );
        }
        for (i, vm) in self.timer_vms.iter_mut().enumerate() {
            *vm = AnmVm::default();
            vm.initialize();
            anm.initialize_vm_ref(
                vm,
                front_anm,
                PHOTO_FRONT_SCRIPT_TIMER_HUNDREDS + i as i32,
            );
        }
    }

    /// Show the DEMO PLAY badge for archive replay playback (created during
    /// front-HUD initialization in the original).
    pub fn show_demo_badge(&mut self, anm: &mut AnmManager) {
        if self.demo_vm_id != 0 {
            return;
        }
        let Some(front_anm) = self.front_anm else {
            return;
        };
        self.demo_vm_id = anm.create_vm_variant0(
            front_anm,
            PHOTO_FRONT_SCRIPT_DEMO_PLAY,
            ANM_DRAW_LAYER_FIRST_FULL_WINDOW,
        );
    }

    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        task: &PhotoTask,
        player: &PhotoPlayer,
    ) {
        if !task.completion_hud_enabled {
            return;
        }
        let Some(front_anm) = self.front_anm else {
            return;
        };
        let timer_current = task.completion_timer.current;
        let timer_subframe = task.completion_timer.subframe;
        let mut clock = timer_current / PHOTO_FRONT_FRAMES_PER_SECOND;
        if clock > PHOTO_FRONT_TIMER_DISPLAY_LIMIT {
            clock = PHOTO_FRONT_TIMER_DISPLAY_LIMIT;
        }
        anm.set_sprite(&mut self.timer_vms[PHOTO_FRONT_TIMER_HUNDREDS], clock / 100 % 10 + PHOTO_FRONT_SPRITE_TIMER_ZERO);
        anm.set_sprite(&mut self.timer_vms[PHOTO_FRONT_TIMER_TENS], clock / 10 % 10 + PHOTO_FRONT_SPRITE_TIMER_ZERO);
        anm.set_sprite(&mut self.timer_vms[PHOTO_FRONT_TIMER_ONES], clock % 10 + PHOTO_FRONT_SPRITE_TIMER_ZERO);
        let fraction = if clock > PHOTO_FRONT_TIMER_DISPLAY_LIMIT {
            PHOTO_FRONT_FRACTION_DISPLAY_LIMIT
        } else {
            let remaining = timer_subframe
                - clock as f32 * PHOTO_FRONT_FRAMES_PER_SECOND as f32;
            (remaining * 100.0 / PHOTO_FRONT_FRAMES_PER_SECOND as f32) as i32
        };
        anm.set_sprite(&mut self.timer_vms[PHOTO_FRONT_TIMER_TENTHS], fraction / 10 % 10 + PHOTO_FRONT_SPRITE_TIMER_ZERO);
        anm.set_sprite(&mut self.timer_vms[PHOTO_FRONT_TIMER_HUNDREDTHS], fraction % 10 + PHOTO_FRONT_SPRITE_TIMER_ZERO);
        for vm in &mut self.timer_vms {
            anm.execute_standalone_vm(vm);
        }
        let mut alpha = PHOTO_FRONT_TIMER_ALPHA_OPAQUE;
        let py = player.player_position.y;
        if py < PHOTO_FRONT_FADED_Y {
            alpha = PHOTO_FRONT_TIMER_ALPHA_FADED;
        } else if py < PHOTO_FRONT_OPAQUE_Y {
            let v = (((py - PHOTO_FRONT_FADED_Y) as u32)
                * u32::from(PHOTO_FRONT_TIMER_ALPHA_OPAQUE - PHOTO_FRONT_TIMER_ALPHA_FADED))
                >> PHOTO_FRONT_FADE_BAND_SHIFT;
            alpha = PHOTO_FRONT_TIMER_ALPHA_FADED + v as u8;
        }
        if self.timer_vms[PHOTO_FRONT_TIMER_HUNDREDS].primary_alpha_interpolation.duration == 0 {
            for vm in &mut self.timer_vms {
                vm.primary_color.a = alpha;
            }
        }
        let _ = front_anm;
        if task.completion_timer.current > 0 {
            let next_second = (task.completion_timer.current + 1) / PHOTO_FRONT_FRAMES_PER_SECOND;
            let current_second = task.completion_timer.current / PHOTO_FRONT_FRAMES_PER_SECOND;
            let interrupt = if current_second < PHOTO_FRONT_FIRST_WARNING_SECONDS
                && next_second >= PHOTO_FRONT_FIRST_WARNING_SECONDS
            {
                Some(PHOTO_FRONT_TIMER_TEN_SECOND_INTERRUPT)
            } else if current_second < PHOTO_FRONT_LAST_WARNING_SECONDS
                && next_second >= PHOTO_FRONT_LAST_WARNING_SECONDS
            {
                Some(PHOTO_FRONT_TIMER_FIVE_SECOND_INTERRUPT)
            } else {
                None
            };
            if let Some(intr) = interrupt {
                for vm in &mut self.timer_vms {
                    vm.pending_interrupt = intr;
                }
            }
        }
    }

    pub fn draw(
        &self,
        anm: &mut AnmManager,
        rec: &mut Recorder,
        task: &PhotoTask,
        first_capture_frame: bool,
    ) {
        if task.gameplay_load_active {
            return;
        }
        if !first_capture_frame {
            for vm in &self.timer_vms {
                let mut vm = vm.clone();
                anm.draw_external_vm(&mut vm, rec);
            }
        }
    }
}
