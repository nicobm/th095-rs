//! TH095 replay container `replay/*.rpy` (`ReplayFileFormat.hpp`).

use crate::formats::cfg::Config;
use crate::formats::crypt::{Cipher, cipher, decrypt, encrypt};
use crate::formats::lzss;

pub const REPLAY_FILE_MAGIC: u32 = 0x7235_3974; // "t95r"
pub const REPLAY_FILE_FORMAT_VERSION: u16 = 1;
pub const REPLAY_FILE_GAME_VERSION_102A: u32 = 0x102;
pub const REPLAY_USER_DATA_MAGIC: u32 = 0x5245_5355; // "USER"
pub const REPLAY_FILE_HEADER_SIZE: usize = 0x24;
pub const REPLAY_INPUT_DATA_SIZE: usize = 0xf8;
pub const REPLAY_INPUT_FRAME_SIZE: usize = 6;
pub const REPLAY_RECORDING_INPUT_ALLOCATION_SIZE: usize = 0x69780;
pub const REPLAY_RECORDING_FPS_ALLOCATION_SIZE: usize = 0x11940;

pub const PAYLOAD_OUTER: Cipher = cipher(0xaa, 0xe1, 0x400, usize::MAX);
pub const PAYLOAD_INNER: Cipher = cipher(0x3d, 0x7a, 0x80, usize::MAX);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayFileHeader {
    pub magic: u32,
    pub version: u16,
    pub unknown_006: [u8; 6],
    pub user_data_offset: u32,
    pub game_version: u32,
    pub unknown_014: [u8; 8],
    pub compressed_payload_size: u32,
    pub decompressed_payload_size: u32,
}

impl Default for ReplayFileHeader {
    fn default() -> Self {
        Self {
            magic: REPLAY_FILE_MAGIC,
            version: REPLAY_FILE_FORMAT_VERSION,
            unknown_006: [0; 6],
            user_data_offset: 0,
            game_version: REPLAY_FILE_GAME_VERSION_102A,
            unknown_014: [0; 8],
            compressed_payload_size: 0,
            decompressed_payload_size: 0,
        }
    }
}

impl ReplayFileHeader {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < REPLAY_FILE_HEADER_SIZE {
            return None;
        }
        let mut unknown_006 = [0u8; 6];
        unknown_006.copy_from_slice(&b[6..12]);
        let mut unknown_014 = [0u8; 8];
        unknown_014.copy_from_slice(&b[0x14..0x1c]);
        Some(Self {
            magic: u32::from_le_bytes(b[0..4].try_into().ok()?),
            version: u16::from_le_bytes([b[4], b[5]]),
            unknown_006,
            user_data_offset: u32::from_le_bytes(b[0x0c..0x10].try_into().ok()?),
            game_version: u32::from_le_bytes(b[0x10..0x14].try_into().ok()?),
            unknown_014,
            compressed_payload_size: u32::from_le_bytes(b[0x1c..0x20].try_into().ok()?),
            decompressed_payload_size: u32::from_le_bytes(b[0x20..0x24].try_into().ok()?),
        })
    }

    pub fn to_bytes(&self) -> [u8; REPLAY_FILE_HEADER_SIZE] {
        let mut out = [0u8; REPLAY_FILE_HEADER_SIZE];
        out[0..4].copy_from_slice(&self.magic.to_le_bytes());
        out[4..6].copy_from_slice(&self.version.to_le_bytes());
        out[6..12].copy_from_slice(&self.unknown_006);
        out[0x0c..0x10].copy_from_slice(&self.user_data_offset.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&self.game_version.to_le_bytes());
        out[0x14..0x1c].copy_from_slice(&self.unknown_014);
        out[0x1c..0x20].copy_from_slice(&self.compressed_payload_size.to_le_bytes());
        out[0x20..0x24].copy_from_slice(&self.decompressed_payload_size.to_le_bytes());
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplayInputData {
    pub score_entry_index: u16,
    pub scene_group: i8,
    pub scene_index: i8,
    pub rng_seed: u16,
    pub unknown_006: u8,
    pub replay_name: [u8; 9],
    pub timestamp: i32,
    pub score: i32,
    pub recorded_configuration: Config,
    pub slow_rate: f32,
    pub unknown_0e4: [u8; 0x0c],
    pub input_stream_size: u32,
    pub fps_stream_size: u32,
}

impl ReplayInputData {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < REPLAY_INPUT_DATA_SIZE {
            return None;
        }
        let mut replay_name = [0u8; 9];
        replay_name.copy_from_slice(&b[0x07..0x10]);
        let recorded_configuration = Config::from_bytes_raw(&b[0x18..0xe0])?;
        let mut unknown_0e4 = [0u8; 0x0c];
        unknown_0e4.copy_from_slice(&b[0xe4..0xf0]);
        Some(Self {
            score_entry_index: u16::from_le_bytes([b[0], b[1]]),
            scene_group: b[2] as i8,
            scene_index: b[3] as i8,
            rng_seed: u16::from_le_bytes([b[4], b[5]]),
            unknown_006: b[6],
            replay_name,
            timestamp: i32::from_le_bytes(b[0x10..0x14].try_into().ok()?),
            score: i32::from_le_bytes(b[0x14..0x18].try_into().ok()?),
            recorded_configuration,
            slow_rate: f32::from_le_bytes(b[0xe0..0xe4].try_into().ok()?),
            unknown_0e4,
            input_stream_size: u32::from_le_bytes(b[0xf0..0xf4].try_into().ok()?),
            fps_stream_size: u32::from_le_bytes(b[0xf4..0xf8].try_into().ok()?),
        })
    }

    pub fn to_bytes(&self) -> [u8; REPLAY_INPUT_DATA_SIZE] {
        let mut out = [0u8; REPLAY_INPUT_DATA_SIZE];
        out[0..2].copy_from_slice(&self.score_entry_index.to_le_bytes());
        out[2] = self.scene_group as u8;
        out[3] = self.scene_index as u8;
        out[4..6].copy_from_slice(&self.rng_seed.to_le_bytes());
        out[6] = self.unknown_006;
        out[0x07..0x10].copy_from_slice(&self.replay_name);
        out[0x10..0x14].copy_from_slice(&self.timestamp.to_le_bytes());
        out[0x14..0x18].copy_from_slice(&self.score.to_le_bytes());
        out[0x18..0xe0].copy_from_slice(&self.recorded_configuration.to_bytes());
        out[0xe0..0xe4].copy_from_slice(&self.slow_rate.to_le_bytes());
        out[0xe4..0xf0].copy_from_slice(&self.unknown_0e4);
        out[0xf0..0xf4].copy_from_slice(&self.input_stream_size.to_le_bytes());
        out[0xf4..0xf8].copy_from_slice(&self.fps_stream_size.to_le_bytes());
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplayInputFrame {
    pub current_input: u16,
    pub pressed_input: u16,
    pub released_input: u16,
}

impl ReplayInputFrame {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < REPLAY_INPUT_FRAME_SIZE {
            return None;
        }
        Some(Self {
            current_input: u16::from_le_bytes([b[0], b[1]]),
            pressed_input: u16::from_le_bytes([b[2], b[3]]),
            released_input: u16::from_le_bytes([b[4], b[5]]),
        })
    }

    pub fn to_bytes(&self) -> [u8; REPLAY_INPUT_FRAME_SIZE] {
        let mut out = [0u8; REPLAY_INPUT_FRAME_SIZE];
        out[0..2].copy_from_slice(&self.current_input.to_le_bytes());
        out[2..4].copy_from_slice(&self.pressed_input.to_le_bytes());
        out[4..6].copy_from_slice(&self.released_input.to_le_bytes());
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub header: ReplayFileHeader,
    pub input: ReplayInputData,
    pub frames: Vec<ReplayInputFrame>,
    pub fps_samples: Vec<u8>,
}

impl Replay {
    /// Parses an archive `demoN.rpy` blob (header + encrypted/compressed body).
    pub fn parse(raw: &[u8]) -> Option<Self> {
        let header = ReplayFileHeader::parse(raw)?;
        if header.magic != REPLAY_FILE_MAGIC {
            return None;
        }
        let comp_size = header.compressed_payload_size as usize;
        if REPLAY_FILE_HEADER_SIZE + comp_size > raw.len() {
            return None;
        }
        let mut payload = raw[REPLAY_FILE_HEADER_SIZE..REPLAY_FILE_HEADER_SIZE + comp_size].to_vec();
        let outer = Cipher {
            limit: comp_size,
            ..PAYLOAD_OUTER
        };
        let inner = Cipher {
            limit: comp_size,
            ..PAYLOAD_INNER
        };
        decrypt(&mut payload, outer).ok()?;
        decrypt(&mut payload, inner).ok()?;
        let decompressed = lzss::decompress(&payload, header.decompressed_payload_size as usize).ok()?;
        let input = ReplayInputData::parse(&decompressed[..REPLAY_INPUT_DATA_SIZE.min(decompressed.len())])?;
        let input_stream_size = input.input_stream_size as usize;
        let fps_stream_size = input.fps_stream_size as usize;
        let input_start = REPLAY_INPUT_DATA_SIZE;
        let input_end = input_start.checked_add(input_stream_size)?;
        let fps_end = input_end.checked_add(fps_stream_size)?;
        if fps_end > decompressed.len() {
            return None;
        }
        let mut frames = Vec::new();
        let mut cursor = input_start;
        while cursor + REPLAY_INPUT_FRAME_SIZE <= input_end {
            if let Some(f) = ReplayInputFrame::parse(&decompressed[cursor..]) {
                frames.push(f);
            }
            cursor += REPLAY_INPUT_FRAME_SIZE;
        }
        let fps_samples = decompressed[input_end..fps_end].to_vec();
        Some(Self {
            header,
            input,
            frames,
            fps_samples,
        })
    }

    /// Serializes the container exactly like `ReplayManager::WriteReplay`
    /// (without requiring a `USER` summary/comment, which the loader ignores).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut stream = Vec::with_capacity(
            REPLAY_INPUT_DATA_SIZE + self.frames.len() * REPLAY_INPUT_FRAME_SIZE + self.fps_samples.len(),
        );
        let mut input = self.input.clone();
        input.input_stream_size = (self.frames.len() * REPLAY_INPUT_FRAME_SIZE) as u32;
        input.fps_stream_size = self.fps_samples.len() as u32;
        stream.extend_from_slice(&input.to_bytes());
        for f in &self.frames {
            stream.extend_from_slice(&f.to_bytes());
        }
        stream.extend_from_slice(&self.fps_samples);
        let mut compressed = lzss::compress(&stream);
        let inner = Cipher {
            limit: compressed.len(),
            ..PAYLOAD_INNER
        };
        let outer = Cipher {
            limit: compressed.len(),
            ..PAYLOAD_OUTER
        };
        let _ = encrypt(&mut compressed, inner);
        let _ = encrypt(&mut compressed, outer);
        let mut header = self.header;
        header.magic = REPLAY_FILE_MAGIC;
        header.version = REPLAY_FILE_FORMAT_VERSION;
        header.game_version = REPLAY_FILE_GAME_VERSION_102A;
        header.decompressed_payload_size = stream.len() as u32;
        header.compressed_payload_size = compressed.len() as u32;
        header.user_data_offset = (REPLAY_FILE_HEADER_SIZE + compressed.len()) as u32;
        let mut out = Vec::with_capacity(REPLAY_FILE_HEADER_SIZE + compressed.len());
        out.extend_from_slice(&header.to_bytes());
        out.extend_from_slice(&compressed);
        out
    }
}

/// Archive demo path helper.
pub fn demo_path(index: usize) -> String {
    format!("demo/demo{index}.rpy")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_roundtrip() {
        let mut cfg = Config::new();
        cfg.music_volume = 42;
        let replay = Replay {
            header: ReplayFileHeader::default(),
            input: ReplayInputData {
                score_entry_index: 5,
                scene_group: 0,
                scene_index: 2,
                rng_seed: 0x1234,
                unknown_006: 0,
                replay_name: *b"Replay 1\0",
                timestamp: 123456789,
                score: 7777,
                recorded_configuration: cfg,
                slow_rate: 98.5,
                unknown_0e4: [0; 0x0c],
                input_stream_size: 0,
                fps_stream_size: 0,
            },
            frames: vec![
                ReplayInputFrame {
                    current_input: 1,
                    pressed_input: 1,
                    released_input: 0,
                },
                ReplayInputFrame {
                    current_input: 0,
                    pressed_input: 0,
                    released_input: 1,
                },
            ],
            fps_samples: vec![60, 59, 60],
        };
        let bytes = replay.to_bytes();
        let parsed = Replay::parse(&bytes).expect("parse replay");
        assert_eq!(parsed.frames, replay.frames);
        assert_eq!(parsed.fps_samples, replay.fps_samples);
        assert_eq!(parsed.input.score, 7777);
        assert_eq!(parsed.input.recorded_configuration.music_volume, 42);
    }
}
