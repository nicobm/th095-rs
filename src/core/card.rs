//! `PhotoCardInfo.cpp`: the mission card banner shown at scene start.

use crate::core::anm::{AnmManager, LoadedId};
use crate::core::player::PhotoPlayer;
use crate::core::task::PhotoTask;
use crate::core::timer::Timer;
use crate::core::types::Float3;
use crate::out::drawlist::Recorder;

pub const PHOTO_CARD_TEXT_XOR_KEY: u8 = 0xaa;
pub const PHOTO_CARD_TEXT_SIZE: usize = 0x30;
pub const PHOTO_CARD_INTRO_FRAMES: i32 = 60;
pub const PHOTO_CARD_FINISHING_FRAMES: i32 = 40;
pub const PHOTO_HUD_DIMMED_Y: f32 = 64.0;
pub const PHOTO_HUD_OPAQUE_Y: f32 = 128.0;
pub const PHOTO_HUD_DIMMED_ALPHA: u8 = 0x40;
pub const PHOTO_HUD_OPAQUE_ALPHA: u8 = 0xff;
pub const ASCII_ANM_SCRIPT_CARD_BANNER: i32 = 1;
pub const ASCII_ANM_CARD_BANNER_FINISH: i16 = 1;
pub const TEXT_ANM_SCRIPT_CARD_CAPTION: i32 = 30;
pub const TEXT_ANM_CARD_CAPTION_FINISH: i16 = 1;
pub const PHOTO_CARD_TEXT_XOR: u8 = 0xaa;

#[derive(Clone, Debug)]
pub struct PhotoCardInfo {
    pub background_vm_id: u32,
    pub text_vm_id: u32,
    pub state: i32,
    pub timer: Timer,
    pub saved_screen_fade_color: u32,
    pub text: [u8; PHOTO_CARD_TEXT_SIZE],
}

impl PhotoCardInfo {
    pub fn create(
        encoded_text: &[u8],
        anm: &mut AnmManager,
        ascii_anm: LoadedId,
        text_anm: LoadedId,
        screen_fade_color: u32,
    ) -> Self {
        let mut text = [0u8; PHOTO_CARD_TEXT_SIZE];
        for (i, slot) in text.iter_mut().enumerate() {
            *slot = encoded_text.get(i).copied().unwrap_or(0) ^ PHOTO_CARD_TEXT_XOR_KEY;
        }
        let zero = Float3::ZERO;
        let background_vm_id = anm.create_vm_at_world(
            ascii_anm,
            ASCII_ANM_SCRIPT_CARD_BANNER,
            zero,
            0,
        );
        let text_vm_id = anm.create_vm_at_world(
            text_anm,
            TEXT_ANM_SCRIPT_CARD_CAPTION,
            zero,
            0,
        );
        let string = decode_card_text(&text);
        anm.draw_text_right_vm(text_vm_id, 0xffff_ffff, &string);
        Self {
            background_vm_id,
            text_vm_id,
            state: 0,
            timer: Timer::new(),
            saved_screen_fade_color: screen_fade_color,
            text,
        }
    }

    pub fn begin_finishing(&mut self, anm: &mut AnmManager, clear_color: &mut u32) {
        anm.set_pending_interrupt(self.background_vm_id, ASCII_ANM_CARD_BANNER_FINISH);
        anm.set_pending_interrupt(self.text_vm_id, TEXT_ANM_CARD_CAPTION_FINISH);
        self.state = 1;
        self.timer.initialize();
        *clear_color = self.saved_screen_fade_color;
    }

    pub fn update(
        &mut self,
        anm: &mut AnmManager,
        task: &PhotoTask,
        player: &PhotoPlayer,
        clear_color: &mut u32,
        first_capture_frame: bool,
    ) {
        if task.gameplay_load_active || task.photo_transition_active {
            return;
        }
        if self.state == 1 && self.timer.current > PHOTO_CARD_FINISHING_FRAMES {
            anm.mark_for_deletion(self.background_vm_id);
            anm.mark_for_deletion(self.text_vm_id);
            self.background_vm_id = 0;
            self.text_vm_id = 0;
            return;
        }
        if self.state != 1 && self.timer.current >= PHOTO_CARD_INTRO_FRAMES {
            if *clear_color != 0 {
                self.saved_screen_fade_color = *clear_color;
            }
            *clear_color = 0;
        }
        let mut alpha = PHOTO_HUD_OPAQUE_ALPHA;
        if first_capture_frame {
            if let Some(vm) = anm.get_vm_mut(self.background_vm_id) {
                vm.flags &= !crate::core::anm::F_DRAW_ENABLED;
            }
            if let Some(vm) = anm.get_vm_mut(self.text_vm_id) {
                vm.flags &= !crate::core::anm::F_DRAW_ENABLED;
            }
        } else {
            if let Some(vm) = anm.get_vm_mut(self.background_vm_id) {
                vm.flags |= crate::core::anm::F_DRAW_ENABLED;
            }
            if let Some(vm) = anm.get_vm_mut(self.text_vm_id) {
                vm.flags |= crate::core::anm::F_DRAW_ENABLED;
            }
            if player.player_position.y < PHOTO_HUD_DIMMED_Y {
                alpha = PHOTO_HUD_DIMMED_ALPHA;
            } else if player.player_position.y < PHOTO_HUD_OPAQUE_Y {
                let v = (((player.player_position.y - PHOTO_HUD_DIMMED_Y) as u32)
                    * u32::from(PHOTO_HUD_OPAQUE_ALPHA - PHOTO_HUD_DIMMED_ALPHA))
                    >> 6;
                alpha = PHOTO_HUD_DIMMED_ALPHA + v as u8;
            }
        }
        if let Some(vm) = anm.get_vm_mut(self.background_vm_id) {
            vm.primary_color.a = alpha;
        }
        if let Some(vm) = anm.get_vm_mut(self.text_vm_id) {
            vm.primary_color.a = alpha;
        }
        self.timer.tick();
    }

    pub fn draw(&self, _anm: &mut AnmManager, _rec: &mut Recorder) {}

    pub fn comment_text(&self) -> Vec<u8> {
        let end = self.text.iter().position(|&b| b == 0).unwrap_or(self.text.len());
        self.text[..end].to_vec()
    }
}

fn decode_card_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    crate::formats::sjis::decode(&bytes[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_card_text_is_xored_and_terminated_for_comments() {
        let plain = b"MDLZ";
        let mut padded = [0u8; PHOTO_CARD_TEXT_SIZE];
        padded[..plain.len()].copy_from_slice(plain);
        let encoded: Vec<u8> = padded.iter().map(|b| b ^ PHOTO_CARD_TEXT_XOR_KEY).collect();
        let mut anm = AnmManager::default();
        let card = PhotoCardInfo::create(&encoded, &mut anm, 0, 0, 0x1122_3344);
        assert_eq!(card.comment_text(), plain);
        assert_eq!(card.saved_screen_fade_color, 0x1122_3344);
        assert_eq!(decode_card_text(&card.text), "MDLZ");
    }
}
