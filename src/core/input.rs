//! TH095 input state (`ControllerInputSlot.hpp`, `Controller.cpp`).
//!
//! Bit layout (shared by keyboard, replay records and gameplay):
//! 0 Aim/Focus, 1 Photo/Shot, 2 Shift modifier (also sets Aim),
//! 3 Menu/Pause, 4 Up, 5 Down, 6 Left, 7 Right, 8 Skip, 9 Q, 10 S,
//! 11 Home/P, 12 Enter, 13 D, 14 Reset/R, 15 L.

pub const AIM: u16 = 1 << 0;
pub const PHOTO: u16 = 1 << 1;
pub const SHIFT_MODIFIER: u16 = 1 << 2;
pub const MENU: u16 = 1 << 3;
pub const UP: u16 = 1 << 4;
pub const DOWN: u16 = 1 << 5;
pub const LEFT: u16 = 1 << 6;
pub const RIGHT: u16 = 1 << 7;
pub const SKIP: u16 = 1 << 8;
pub const KEY_Q: u16 = 1 << 9;
pub const KEY_S: u16 = 1 << 10;
pub const KEY_HOME: u16 = 1 << 11;
pub const ENTER: u16 = 1 << 12;
pub const KEY_D: u16 = 1 << 13;
pub const KEY_R: u16 = 1 << 14;
pub const KEY_L: u16 = 1 << 15;

// Convenience aliases used by the ported code.
pub const SHOT: u16 = PHOTO;
pub const FOCUS: u16 = AIM;
pub const BOMB: u16 = AIM;
pub const PAUSE: u16 = MENU;

pub const UP_LEFT: u16 = UP | LEFT;
pub const UP_RIGHT: u16 = UP | RIGHT;
pub const DOWN_LEFT: u16 = DOWN | LEFT;
pub const DOWN_RIGHT: u16 = DOWN | RIGHT;
pub const DIRECTION: u16 = UP | DOWN | LEFT | RIGHT;

pub const MENU_CONFIRM: u16 = ENTER | PHOTO;
pub const MENU_CANCEL: u16 = MENU | AIM;
pub const DEMO_INTERRUPT: u16 = AIM | PHOTO | MENU | KEY_Q | KEY_S | ENTER;

pub const INPUT_BUTTON_BIT_COUNT: usize = 16;
pub const INPUT_REPEAT_DELAY_FRAMES: u16 = 26;
pub const INPUT_REPEAT_INTERVAL_FRAMES: u16 = 8;

pub const CONTROLLER_INPUT_SLOT_COUNT: usize = 3;
pub const CONTROLLER_INPUT_SLOT_PRIMARY: usize = 0;
pub const CONTROLLER_INPUT_SLOT_SECONDARY: usize = 1;
pub const CONTROLLER_INPUT_SLOT_COMBINED: usize = 2;

pub const GAME_CONFIG_CONTROLLER_DEVICE_0: u8 = 0;
pub const GAME_CONFIG_CONTROLLER_DEVICE_1: u8 = 1;
pub const GAME_CONFIG_CONTROLLER_NO_DEVICE: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadState {
    /// Button n is set in bit n (raw DirectInput button high bits / WinMM).
    pub buttons: u32,
    pub x: i32,
    pub y: i32,
    pub x_threshold: i32,
    pub y_threshold: i32,
}

impl PadState {
    pub fn button(&self, n: i16) -> bool {
        if n < 0 {
            return false;
        }
        let idx = (n as u32) & 31;
        (self.buttons >> idx) & 1 != 0
    }

    pub fn first_button(&self) -> i16 {
        if self.buttons == 0 {
            -1
        } else {
            self.buttons.trailing_zeros() as i16
        }
    }
}

/// Nine-button controller mapping (`ControllerButtonMapping`, 0x12 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControllerButtonMapping {
    pub aim_button: i16,
    pub photo_button: i16,
    pub focus_button: i16,
    pub menu_button: i16,
    pub up_button: i16,
    pub down_button: i16,
    pub left_button: i16,
    pub right_button: i16,
    pub skip_button: i16,
}

impl Default for ControllerButtonMapping {
    fn default() -> Self {
        Self {
            aim_button: 1,
            photo_button: 0,
            focus_button: 9,
            menu_button: 2,
            up_button: -1,
            down_button: -1,
            left_button: -1,
            right_button: -1,
            skip_button: 1,
        }
    }
}

impl ControllerButtonMapping {
    pub fn as_array(&self) -> [i16; 9] {
        [
            self.aim_button,
            self.photo_button,
            self.focus_button,
            self.menu_button,
            self.up_button,
            self.down_button,
            self.left_button,
            self.right_button,
            self.skip_button,
        ]
    }

    pub fn from_array(a: [i16; 9]) -> Self {
        Self {
            aim_button: a[0],
            photo_button: a[1],
            focus_button: a[2],
            menu_button: a[3],
            up_button: a[4],
            down_button: a[5],
            left_button: a[6],
            right_button: a[7],
            skip_button: a[8],
        }
    }
}

/// Live input word plus the held-frame repeat state (`ControllerInputSlot`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputBinding {
    pub current: u16,
    pub previous: u16,
    pub repeated: u16,
    pub pressed: u16,
    pub released: u16,
    pub hold_counters: [u16; INPUT_BUTTON_BIT_COUNT],
    pub joystick_mapping: ControllerButtonMapping,
    pub virtual_key_mapping: ControllerButtonMapping,
    pub direct_input_scan_code_mapping: ControllerButtonMapping,
}

impl Default for InputBinding {
    fn default() -> Self {
        Self {
            current: 0,
            previous: 0,
            repeated: 0,
            pressed: 0,
            released: 0,
            hold_counters: [0; INPUT_BUTTON_BIT_COUNT],
            joystick_mapping: ControllerButtonMapping::default(),
            virtual_key_mapping: ControllerButtonMapping {
                aim_button: 'z' as i16,
                photo_button: 'x' as i16,
                focus_button: 0x10,
                menu_button: 0x1b,
                up_button: 0x26,
                down_button: 0x28,
                left_button: 0x25,
                right_button: 0x27,
                skip_button: 0x11,
            },
            direct_input_scan_code_mapping: ControllerButtonMapping {
                aim_button: 0x2c,
                photo_button: 0x2d,
                focus_button: 0x2a,
                menu_button: 0x01,
                up_button: 0x48,
                down_button: 0x50,
                left_button: 0x4b,
                right_button: 0x4d,
                skip_button: 0x1d,
            },
        }
    }
}

impl InputBinding {
    pub fn current_dword(&self) -> u32 {
        u32::from(self.current) | (u32::from(self.previous) << 16)
    }

    pub fn is_active_inline(&self, mask: u16) -> bool {
        (self.pressed & mask) != 0 || (self.repeated & mask) != 0
    }

    pub fn is_repeated(&self, mask: u16) -> bool {
        self.is_active_inline(mask)
    }
}

/// Separate replay input history (`ReplayInputHistory`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplayInputHistory {
    pub current: u16,
    pub previous: u16,
    pub repeat: u16,
    pub pressed: u16,
    pub released: u16,
    pub held_frames: [u16; INPUT_BUTTON_BIT_COUNT],
}

impl ReplayInputHistory {
    /// `ControllerInputSlot::UpdateReplayHistory` (0x4353B0): preserves the
    /// target quirk that only bit 0 is set in `repeat`.
    pub fn update(&mut self) {
        let mut bits = self.current;
        for i in 0..INPUT_BUTTON_BIT_COUNT {
            if bits & 1 != 0 {
                self.held_frames[i] = self.held_frames[i].wrapping_add(1);
                if self.held_frames[i] >= INPUT_REPEAT_DELAY_FRAMES {
                    self.repeat |= 1;
                    self.held_frames[i] -= INPUT_REPEAT_INTERVAL_FRAMES;
                }
            } else {
                self.held_frames[i] = 0;
            }
            bits >>= 1;
        }
        let changed = self.current ^ self.previous;
        self.pressed = changed & self.current;
        self.released = changed & !self.current;
    }
}

/// `MergeJoystickInput`: configured pad buttons plus axis directions.
pub fn merge_joystick_input(buttons: u16, binding: &InputBinding, pad: &PadState) -> u16 {
    let mut out = buttons;
    let m = &binding.joystick_mapping;
    for (button, action) in [
        (m.aim_button, AIM),
        (m.photo_button, PHOTO),
        (m.menu_button, MENU),
    ] {
        if button >= 0 {
            let mask = 1u32 << ((button as u32) & 31);
            if pad.buttons & mask != 0 {
                out |= action;
            }
        }
    }
    if pad.x < -pad.x_threshold {
        out |= LEFT;
    }
    if pad.y < -pad.y_threshold {
        out |= UP;
    }
    if pad.x > pad.x_threshold {
        out |= RIGHT;
    }
    if pad.y > pad.y_threshold {
        out |= DOWN;
    }
    out
}

/// `GetInput` repeat/hold update for one slot.
pub fn poll_input_frame(binding: &mut InputBinding, keyboard_mask: u16, pad: &PadState) -> u16 {
    let merged = merge_joystick_input(keyboard_mask, binding, pad);
    binding.previous = binding.current;
    binding.current = merged;
    let mut repeat: u16 = 1;
    let mut bits = merged;
    binding.repeated = 0;
    for i in 0..INPUT_BUTTON_BIT_COUNT {
        if bits & 1 != 0 {
            binding.hold_counters[i] = binding.hold_counters[i].wrapping_add(1);
            if binding.hold_counters[i] >= INPUT_REPEAT_DELAY_FRAMES {
                binding.repeated |= repeat;
                binding.hold_counters[i] -= INPUT_REPEAT_INTERVAL_FRAMES;
            }
        } else {
            binding.hold_counters[i] = 0;
        }
        bits >>= 1;
        repeat <<= 1;
    }
    let changed = binding.current ^ binding.previous;
    binding.pressed = changed & binding.current;
    binding.released = changed & !binding.current;
    merged
}

/// Key name to TH095 input word used by `TH095_SCRIPT_KEYS`. Numeric masks in
/// decimal or 0x hex are also accepted.
pub fn script_key_mask(name: &str) -> u16 {
    fn numeric(text: &str) -> Option<u16> {
        if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            u16::from_str_radix(hex, 16).ok()
        } else if text.chars().all(|c| c.is_ascii_digit()) && !text.is_empty() {
            text.parse::<u16>().ok()
        } else {
            None
        }
    }
    let mut mask = 0u16;
    for part in name.split('+') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let lower = part.to_ascii_lowercase();
        let bit = match lower.as_str() {
            "up" | "w" => UP,
            "down" | "s" => DOWN | KEY_S,
            "left" | "a" => LEFT,
            "right" | "d" => RIGHT | KEY_D,
            "shoot" | "shot" | "photo" | "j" | "z" => PHOTO,
            "aim" | "focus" | "k" | "x" => AIM,
            "shift" | "l" => AIM | SHIFT_MODIFIER,
            "menu" | "pause" | "esc" => MENU,
            "skip" | "i" | "ctrl" => SKIP,
            "enter" | "return" => ENTER,
            "q" => KEY_Q,
            "r" | "reset" => KEY_R,
            "home" | "p" => KEY_HOME,
            "filter" => KEY_L,
            other => numeric(other).unwrap_or(0),
        };
        mask |= bit;
    }
    mask
}

/// `TH095_SCRIPT_KEYS`: comma/newline-separated `frame:key`, `start-end:key`
/// ranges (inclusive frames), with optional `#` comments.
pub fn parse_key_ranges(spec: &str) -> Option<Vec<(u32, u32, u16)>> {
    let mut entries = Vec::new();
    for line in spec.lines() {
        let line = line.split('#').next().unwrap_or("");
        for raw in line.split(',') {
            let item = raw.trim();
            if item.is_empty() {
                continue;
            }
            let (range, key) = item.split_once(':')?;
            let (start, end) = match range.split_once('-') {
                Some((a, b)) => (a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?),
                None => {
                    let frame = range.trim().parse::<u32>().ok()?;
                    (frame, frame)
                }
            };
            if end < start {
                return None;
            }
            let mask = script_key_mask(key);
            if mask == 0 {
                return None;
            }
            entries.push((start, end, mask));
        }
    }
    Some(entries)
}

pub fn script_keys_mask(entries: &[(u32, u32, u16)], frame: u64) -> u16 {
    let Ok(frame) = u32::try_from(frame) else {
        return 0;
    };
    entries
        .iter()
        .filter(|&&(start, end, _)| frame >= start && frame <= end)
        .fold(0u16, |mask, &(_, _, bits)| mask | bits)
}

/// Debug input script (`TH095_INPUT`): whitespace/comma-separated `mask` or
/// `frames:mask` entries, `#` comments; decimal or 0x hex.
pub fn parse_script(s: &str) -> Option<Vec<u16>> {
    let parse_num = |t: &str| {
        t.strip_prefix("0x")
            .map_or_else(|| t.parse::<u16>().ok(), |h| u16::from_str_radix(h, 16).ok())
    };
    let mut out = Vec::new();
    for line in s.lines() {
        let line = line.split('#').next().unwrap_or("");
        for item in line.split([',', ' ', '\t']).filter(|t| !t.is_empty()) {
            let (frames, mask) = match item.split_once(':') {
                Some((n, m)) => (n.parse::<usize>().ok()?, parse_num(m)?),
                None => (1, parse_num(item)?),
            };
            out.extend(std::iter::repeat_n(mask, frames));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_repeat_timing() {
        let mut b = InputBinding::default();
        let pad = PadState::default();
        for frame in 1..=25 {
            let w = poll_input_frame(&mut b, PHOTO, &pad);
            assert_eq!(w, PHOTO);
            assert_eq!(b.pressed, if frame == 1 { PHOTO } else { 0 });
            assert_eq!(b.repeated, 0);
        }
        let _ = poll_input_frame(&mut b, PHOTO, &pad);
        assert_eq!(b.hold_counters[1], 18);
        assert_ne!(b.repeated & PHOTO, 0);
    }

    #[test]
    fn replay_history_only_sets_bit_zero_of_repeat() {
        let mut h = ReplayInputHistory::default();
        h.current = 0x0003;
        for _ in 0..30 {
            h.update();
        }
        assert_eq!(h.repeat, 1);
        assert!(h.held_frames[0] < 26 && h.held_frames[1] < 26);
    }

    #[test]
    fn joystick_merge_matches_default_binding() {
        let b = InputBinding::default();
        let pad = PadState {
            buttons: 0b111,
            x: 700,
            y: -700,
            x_threshold: 600,
            y_threshold: 600,
        };
        // aim=1, photo=0, menu=2 all pressed.
        assert_eq!(
            merge_joystick_input(0, &b, &pad),
            AIM | PHOTO | MENU | RIGHT | UP
        );
    }

    #[test]
    fn script_key_ranges_parse_and_resolve() {
        let ranges = parse_key_ranges("20-23:z,30:enter,40-43:s+aim,50-51:x").expect("ranges");
        assert_eq!(script_keys_mask(&ranges, 20), PHOTO);
        assert_eq!(script_keys_mask(&ranges, 30), ENTER);
        assert_eq!(script_keys_mask(&ranges, 40), DOWN | KEY_S | AIM);
        assert_eq!(script_keys_mask(&ranges, 50), AIM);
        assert_eq!(script_keys_mask(&ranges, 19), 0);
        assert!(parse_key_ranges("x:z").is_none());
    }
}
