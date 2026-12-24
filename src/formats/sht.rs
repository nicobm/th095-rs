//! TH095 `player.sht` movement/size header (`PhotoShtFile.hpp`, `LoadSht`).

use std::f32::consts::FRAC_PI_4;

pub const SHT_HEADER_SIZE: usize = 0x24;
pub const SHT_LEVEL_SIZE: usize = 8;
pub const SHT_DESCRIPTOR_STRIDE: usize = 0x38;

#[derive(Debug, thiserror::Error)]
pub enum ShtError {
    #[error("sht file truncated")]
    Truncated,
    #[error("bad descriptor offset {0:#x}")]
    BadDescriptor(usize),
}

pub type Result<T> = std::result::Result<T, ShtError>;

#[derive(Clone, Debug, PartialEq)]
pub struct ShotPowerLevel {
    pub descriptor_offset: u32,
    pub unknown_004: i32,
    pub entries: Vec<[u8; SHT_DESCRIPTOR_STRIDE]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoSht {
    pub unknown_000: u16,
    pub shot_power_level_count: u16,
    pub hurtbox_size: f32,
    pub graze_size: f32,
    pub unknown_00c: f32,
    pub photo_target_size: f32,
    pub normal_axis_speed: f32,
    pub focused_axis_speed: f32,
    pub normal_diagonal_speed: f32,
    pub focused_diagonal_speed: f32,
    pub power_levels: Vec<ShotPowerLevel>,
}

impl PhotoSht {
    /// Parses and computes the diagonal speeds (`LoadSht` in `PhotoGame.cpp`).
    pub fn parse(raw: &[u8]) -> Result<Self> {
        if raw.len() < SHT_HEADER_SIZE {
            return Err(ShtError::Truncated);
        }
        let unknown_000 = u16::from_le_bytes([raw[0], raw[1]]);
        let shot_power_level_count = u16::from_le_bytes([raw[2], raw[3]]);
        let hurtbox_size = f32::from_le_bytes(raw[4..8].try_into().map_err(|_| ShtError::Truncated)?);
        let graze_size = f32::from_le_bytes(raw[8..12].try_into().map_err(|_| ShtError::Truncated)?);
        let unknown_00c = f32::from_le_bytes(raw[12..16].try_into().map_err(|_| ShtError::Truncated)?);
        let photo_target_size = f32::from_le_bytes(raw[16..20].try_into().map_err(|_| ShtError::Truncated)?);
        let normal_axis_speed = f32::from_le_bytes(raw[20..24].try_into().map_err(|_| ShtError::Truncated)?);
        let focused_axis_speed = f32::from_le_bytes(raw[24..28].try_into().map_err(|_| ShtError::Truncated)?);
        let levels_end = SHT_HEADER_SIZE + shot_power_level_count as usize * SHT_LEVEL_SIZE;
        if raw.len() < levels_end {
            return Err(ShtError::Truncated);
        }
        let mut power_levels = Vec::with_capacity(shot_power_level_count as usize);
        for i in 0..shot_power_level_count as usize {
            let o = SHT_HEADER_SIZE + i * SHT_LEVEL_SIZE;
            let descriptor_offset = u32::from_le_bytes(raw[o..o + 4].try_into().map_err(|_| ShtError::Truncated)?);
            let unknown_004 = i32::from_le_bytes(raw[o + 4..o + 8].try_into().map_err(|_| ShtError::Truncated)?);
            let mut entries = Vec::new();
            let mut cursor = descriptor_offset as usize;
            loop {
                if cursor + 2 > raw.len() {
                    return Err(ShtError::BadDescriptor(cursor));
                }
                let interval = i16::from_le_bytes([raw[cursor], raw[cursor + 1]]);
                if interval < 0 {
                    break;
                }
                if cursor + SHT_DESCRIPTOR_STRIDE > raw.len() {
                    return Err(ShtError::BadDescriptor(cursor));
                }
                let mut entry = [0u8; SHT_DESCRIPTOR_STRIDE];
                entry.copy_from_slice(&raw[cursor..cursor + SHT_DESCRIPTOR_STRIDE]);
                entries.push(entry);
                cursor += SHT_DESCRIPTOR_STRIDE;
            }
            power_levels.push(ShotPowerLevel {
                descriptor_offset,
                unknown_004,
                entries,
            });
        }
        let normal_diagonal_speed = normal_axis_speed * FRAC_PI_4.sin();
        let focused_diagonal_speed = focused_axis_speed * FRAC_PI_4.sin();
        Ok(Self {
            unknown_000,
            shot_power_level_count,
            hurtbox_size,
            graze_size,
            unknown_00c,
            photo_target_size,
            normal_axis_speed,
            focused_axis_speed,
            normal_diagonal_speed,
            focused_diagonal_speed,
            power_levels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_player_sht_header() {
        let mut d = vec![0u8; 0x200];
        d[0..2].copy_from_slice(&2u16.to_le_bytes());
        d[2..4].copy_from_slice(&1u16.to_le_bytes());
        d[4..8].copy_from_slice(&2.0f32.to_le_bytes());
        d[8..12].copy_from_slice(&2.8f32.to_le_bytes());
        d[16..20].copy_from_slice(&24.0f32.to_le_bytes());
        d[20..24].copy_from_slice(&5.0f32.to_le_bytes());
        d[24..28].copy_from_slice(&2.3f32.to_le_bytes());
        d[0x24..0x28].copy_from_slice(&0x34u32.to_le_bytes());
        d[0x70..0x72].copy_from_slice(&(-1i16).to_le_bytes());
        d[0x34..0x36].copy_from_slice(&10i16.to_le_bytes());
        d[0x34 + 0x38..0x34 + 0x38 + 2].copy_from_slice(&(-1i16).to_le_bytes());
        let sht = PhotoSht::parse(&d).expect("parse sht");
        assert_eq!(sht.hurtbox_size, 2.0);
        assert_eq!(sht.normal_diagonal_speed, 5.0 * FRAC_PI_4.sin());
        assert_eq!(sht.power_levels[0].entries.len(), 1);
    }
}
