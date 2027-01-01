//! TH095 persistent configuration (`th095.cfg`, 0xC8 bytes).

use crate::core::input::{
    ControllerButtonMapping, GAME_CONFIG_CONTROLLER_DEVICE_0,
    GAME_CONFIG_CONTROLLER_DEVICE_1, GAME_CONFIG_CONTROLLER_NO_DEVICE,
};
use crate::formats::reader::{put_i16, u16_at, u32_at};

pub const SIZE: usize = 0xc8;
pub const VERSION: u32 = 0x0009_5001;
pub const DEFAULT_PAD_AXIS: i16 = 600;
pub const DEFAULT_MUSIC_VOLUME: i8 = 100;
pub const DEFAULT_SFX_VOLUME: i8 = 80;
pub const DEFAULT_EFFECT_QUALITY: u8 = 2;
pub const FRAME_SKIP_LIMIT: u8 = 3;
pub const EFFECT_QUALITY_LIMIT: u8 = 3;
pub const TOGGLE_LIMIT: u8 = 2;
pub const BINDING_SLOT_COUNT: usize = 6;

pub const COLOR_MODE_32BIT: u8 = 0;
pub const COLOR_MODE_16BIT: u8 = 1;
pub const COLOR_MODE_COUNT: u8 = 2;

pub const MUSIC_MODE_DISABLED: u8 = 0;
pub const MUSIC_MODE_WAV: u8 = 1;
pub const MUSIC_MODE_MIDI: u8 = 2;
pub const MUSIC_MODE_COUNT: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ConfigOptions(pub u32);

impl ConfigOptions {
    pub fn force_16bit_textures(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn use_reference_rasterizer(self) -> bool {
        self.0 & 2 != 0
    }
    pub fn disable_fog(self) -> bool {
        self.0 & 4 != 0
    }
    pub fn disable_direct_input(self) -> bool {
        self.0 & 8 != 0
    }
    pub fn preload_music(self) -> bool {
        self.0 & 0x10 != 0
    }
    pub fn disable_vsync(self) -> bool {
        self.0 & 0x20 != 0
    }
    pub fn disable_text_background_detection(self) -> bool {
        self.0 & 0x40 != 0
    }
    pub fn set(&mut self, bit: u32, on: bool) {
        if on {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Six serialized mappings: primary joy/vkey/dik, secondary joy/vkey/dik.
    pub bindings: [ControllerButtonMapping; BINDING_SLOT_COUNT],
    pub unknown_06c: [u8; 0x38],
    pub version: u32,
    pub pad_x_axis: i16,
    pub pad_y_axis: i16,
    pub color_mode_16bit: u8,
    pub music_mode: u8,
    pub play_sounds: u8,
    pub windowed: u8,
    pub frameskip_config: u8,
    pub effect_quality: u8,
    pub controller_assignments: [u8; 3],
    pub music_volume: i8,
    pub sfx_volume: i8,
    pub unknown_0b7: [u8; 0x0d],
    pub options: ConfigOptions,
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

impl Config {
    /// `GameConfiguration::Initialize` (0x420FX): TH095 defaults.
    pub fn new() -> Self {
        let primary_joystick = ControllerButtonMapping::default();
        let primary_virtual = ControllerButtonMapping {
            aim_button: b'Z' as i16,
            photo_button: b'X' as i16,
            focus_button: 0x10,
            menu_button: 0x1b,
            up_button: 0x26,
            down_button: 0x28,
            left_button: 0x25,
            right_button: 0x27,
            skip_button: 0x11,
        };
        let primary_scan = ControllerButtonMapping {
            aim_button: 0x2c,
            photo_button: 0x2d,
            focus_button: 0x2a,
            menu_button: 0x01,
            up_button: 0x48,
            down_button: 0x50,
            left_button: 0x4b,
            right_button: 0x4d,
            skip_button: 0x1d,
        };
        Self {
            bindings: [
                primary_joystick,
                primary_virtual,
                primary_scan,
                primary_joystick,
                primary_virtual,
                primary_scan,
            ],
            unknown_06c: [0; 0x38],
            version: VERSION,
            pad_x_axis: DEFAULT_PAD_AXIS,
            pad_y_axis: DEFAULT_PAD_AXIS,
            color_mode_16bit: COLOR_MODE_32BIT,
            music_mode: MUSIC_MODE_WAV,
            play_sounds: 1,
            windowed: 0,
            frameskip_config: 0,
            effect_quality: DEFAULT_EFFECT_QUALITY,
            controller_assignments: [
                GAME_CONFIG_CONTROLLER_DEVICE_0,
                GAME_CONFIG_CONTROLLER_DEVICE_1,
                GAME_CONFIG_CONTROLLER_NO_DEVICE,
            ],
            music_volume: DEFAULT_MUSIC_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            unknown_0b7: [0; 0x0d],
            options: ConfigOptions(0),
        }
    }

    /// Loads and validates a `th095.cfg` image, returning `None` for a missing
    /// or invalid file so startup diagnostics can distinguish defaults.
    pub fn from_bytes_checked(data: &[u8]) -> Option<Self> {
        if data.len() != SIZE {
            return None;
        }
        let cfg = Self::from_bytes_raw(data)?;
        if cfg.color_mode_16bit >= COLOR_MODE_COUNT
            || cfg.music_mode >= MUSIC_MODE_COUNT
            || cfg.play_sounds >= TOGGLE_LIMIT
            || cfg.windowed >= TOGGLE_LIMIT
            || cfg.frameskip_config >= FRAME_SKIP_LIMIT
            || cfg.effect_quality >= EFFECT_QUALITY_LIMIT
            || cfg.version != VERSION
        {
            return None;
        }
        Some(cfg)
    }

    /// Loads and validates a `th095.cfg` image. Invalid files fall back to
    /// defaults, matching `Supervisor::LoadConfig` (0x420FA0).
    pub fn from_bytes(data: &[u8]) -> Self {
        Self::from_bytes_checked(data).unwrap_or_default()
    }

    /// Raw 0xC8 decode without validation (replay snapshots use this).
    pub fn from_bytes_raw(data: &[u8]) -> Option<Self> {
        if data.len() < SIZE {
            return None;
        }
        let mut bindings = [ControllerButtonMapping::default(); BINDING_SLOT_COUNT];
        for (slot, binding) in bindings.iter_mut().enumerate() {
            let base = slot * 0x12;
            let mut a = [0i16; 9];
            for (i, value) in a.iter_mut().enumerate() {
                *value = i16::from_le_bytes([data[base + i * 2], data[base + i * 2 + 1]]);
            }
            *binding = ControllerButtonMapping::from_array(a);
        }
        let mut unknown_06c = [0u8; 0x38];
        unknown_06c.copy_from_slice(&data[0x6c..0xa4]);
        let mut controller_assignments = [0u8; 3];
        controller_assignments.copy_from_slice(&data[0xb2..0xb5]);
        let mut unknown_0b7 = [0u8; 0x0d];
        unknown_0b7.copy_from_slice(&data[0xb7..0xc4]);
        Some(Self {
            bindings,
            unknown_06c,
            version: u32_at(data, 0xa4)?,
            pad_x_axis: u16_at(data, 0xa8)? as i16,
            pad_y_axis: u16_at(data, 0xaa)? as i16,
            color_mode_16bit: data[0xac],
            music_mode: data[0xad],
            play_sounds: data[0xae],
            windowed: data[0xaf],
            frameskip_config: data[0xb0],
            effect_quality: data[0xb1],
            controller_assignments,
            music_volume: data[0xb5] as i8,
            sfx_volume: data[0xb6] as i8,
            unknown_0b7,
            options: ConfigOptions(u32_at(data, 0xc4)?),
        })
    }

    pub fn to_bytes(&self) -> [u8; SIZE] {
        let mut out = [0u8; SIZE];
        for (slot, binding) in self.bindings.iter().enumerate() {
            let base = slot * 0x12;
            for (i, value) in binding.as_array().iter().enumerate() {
                put_i16(&mut out, base + i * 2, *value);
            }
        }
        out[0x6c..0xa4].copy_from_slice(&self.unknown_06c);
        out[0xa4..0xa8].copy_from_slice(&self.version.to_le_bytes());
        put_i16(&mut out, 0xa8, self.pad_x_axis);
        put_i16(&mut out, 0xaa, self.pad_y_axis);
        out[0xac] = self.color_mode_16bit;
        out[0xad] = self.music_mode;
        out[0xae] = self.play_sounds;
        out[0xaf] = self.windowed;
        out[0xb0] = self.frameskip_config;
        out[0xb1] = self.effect_quality;
        out[0xb2..0xb5].copy_from_slice(&self.controller_assignments);
        out[0xb5] = self.music_volume as u8;
        out[0xb6] = self.sfx_volume as u8;
        out[0xb7..0xc4].copy_from_slice(&self.unknown_0b7);
        out[0xc4..0xc8].copy_from_slice(&self.options.0.to_le_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip() {
        let cfg = Config::new();
        let bytes = cfg.to_bytes();
        assert_eq!(bytes.len(), 0xc8);
        assert_eq!(&bytes[0xa4..0xa8], &VERSION.to_le_bytes());
        assert_eq!(Config::from_bytes(&bytes), cfg);
        assert_eq!(Config::from_bytes(&bytes[..10]), Config::new());
    }

    #[test]
    fn invalid_fields_fall_back_to_defaults() {
        let mut bytes = Config::new().to_bytes();
        bytes[0xb0] = 9;
        assert_eq!(Config::from_bytes(&bytes), Config::new());
    }

    #[test]
    fn checked_parse_distinguishes_valid_files_from_defaults() {
        let bytes = Config::new().to_bytes();
        assert_eq!(Config::from_bytes_checked(&bytes), Some(Config::new()));
        assert_eq!(Config::from_bytes_checked(&bytes[..10]), None);
        let mut invalid = bytes;
        invalid[0xb0] = 9;
        assert_eq!(Config::from_bytes_checked(&invalid), None);
    }
}
