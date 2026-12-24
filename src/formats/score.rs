//! TH095 score file (`scoreth095.dat`), scene records (`SC`) and profile
//! record (`ST`), plus Best Shot files (`bestshot/bs_XX_Y.dat`).

use crate::core::rng::Rng;
use crate::core::scene::{
    RESULT_SAVE_SLOT_COUNT, SCENE_DEFINITIONS, SCENE_EXTRA_GROUP, SCENE_GROUP_COUNT,
    SCENE_GROUP_UNLOCK_ATTEMPTS, SCENE_UNLOCK_CAPTURE_REQUIREMENTS,
    SCENE_UNLOCK_GROUP_CAPTURE_REQUIREMENTS, scene_groups,
};
use crate::formats::checksum::calculate_aligned_checksum;
use crate::formats::crypt::cipher;
use crate::formats::lzss;

pub const SCORE_FILE_MAGIC: u32 = 0x3539_4854; // "TH95"
pub const SCORE_FILE_VERSION: u16 = 2;
pub const SCORE_FILE_GAME_VERSION_102A: u32 = 0x102;
pub const SCORE_PAYLOAD_CIPHER: crate::formats::crypt::Cipher =
    cipher(0xac, 0x35, 0x10, usize::MAX);

pub const SCENE_SCORE_RECORD_MAGIC: u16 = 0x4353;
pub const SCENE_SCORE_RECORD_VERSION: u16 = 1;
pub const SCORE_PROFILE_RECORD_MAGIC: u16 = 0x5453;
pub const SCORE_PROFILE_RECORD_VERSION: u16 = 0;

pub const SCORE_FILE_HEADER_SIZE: usize = 0x18;
pub const SCORE_RECORD_HEADER_SIZE: usize = 0x0c;
pub const SCENE_SCORE_RECORD_SIZE: usize = 0x60;
pub const SCORE_PROFILE_RECORD_SIZE: usize = 0x458;
pub const PHOTO_COMMENT_SIZE: usize = 0x50;
pub const SCENE_ATTEMPT_COUNT_MAX: u32 = 999_999;

pub const RESULT_BEST_SHOT_FILE_MAGIC: u32 = 0x5354_5342; // "BSTS"
pub const RESULT_BEST_SHOT_WRITER_GAME_VERSION_102A: u16 = 0x102;
pub const RESULT_BEST_SHOT_FILE_HEADER_SIZE: usize = 0x18;
pub const RESULT_BEST_SHOT_FILE_HEADER_WITH_COMMENT_SIZE: usize = 0x68;
pub const RESULT_BEST_SHOT_A4R4G4B4_BYTES: u8 = 2;
pub const RESULT_BEST_SHOT_BGR24_BYTES: u8 = 3;
pub const RESULT_BEST_SHOT_COMMENT_SIZE: usize = 0x50;
pub const RESULT_BEST_SHOT_PAYLOAD_COMPRESSED_PIXELS: u8 = 1;
pub const RESULT_BEST_SHOT_PAYLOAD_COMMENT_AND_COMPRESSED_PIXELS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ScoreRecordHeader {
    pub magic: u16,
    pub version: u16,
    pub size: u32,
    pub checksum: i32,
}

impl ScoreRecordHeader {
    fn read(b: &[u8]) -> Option<Self> {
        if b.len() < 0x0c {
            return None;
        }
        Some(Self {
            magic: u16::from_le_bytes([b[0], b[1]]),
            version: u16::from_le_bytes([b[2], b[3]]),
            size: u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            checksum: i32::from_le_bytes([b[8], b[9], b[10], b[11]]),
        })
    }

    fn write(&self, out: &mut [u8]) {
        out[0..2].copy_from_slice(&self.magic.to_le_bytes());
        out[2..4].copy_from_slice(&self.version.to_le_bytes());
        out[4..8].copy_from_slice(&self.size.to_le_bytes());
        out[8..12].copy_from_slice(&self.checksum.to_le_bytes());
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneScoreFlagBits(pub u32);

impl SceneScoreFlagBits {
    pub const CAPTURED: u32 = 1;
    pub const BEST_SHOT_LOCKED: u32 = 2;
    pub fn captured(self) -> bool {
        self.0 & Self::CAPTURED != 0
    }
    pub fn set_captured(&mut self, on: bool) {
        if on {
            self.0 |= Self::CAPTURED;
        } else {
            self.0 &= !Self::CAPTURED;
        }
    }
    pub fn best_shot_locked(self) -> bool {
        self.0 & Self::BEST_SHOT_LOCKED != 0
    }
    pub fn set_best_shot_locked(&mut self, on: bool) {
        if on {
            self.0 |= Self::BEST_SHOT_LOCKED;
        } else {
            self.0 &= !Self::BEST_SHOT_LOCKED;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PhotoScoreBreakdown {
    pub final_score: i32,
    pub base_score: i32,
    pub captured_bullet_count: i32,
    pub nearby_target_count: i32,
    pub nearby_target_bonus: i32,
    pub enemy_distance_multiplier: f32,
    pub boss_rate_multiplier: f32,
    /// See `PhotoScoreBreakdown.hpp` bitfield.
    pub flag_bits: u32,
}

impl PhotoScoreBreakdown {
    pub const ENEMY_PHOTOGRAPHED: u32 = 1 << 0;
    pub const SELF_PHOTOGRAPHED: u32 = 1 << 1;
    pub const TWO_SHOT: u32 = 1 << 2;
    pub const BOSS_RATE_APPLIED: u32 = 1 << 3;
    pub const NEARBY_BONUS: u32 = 1 << 4;
    pub const SHOW_GEOMETRIC: u32 = 1 << 5;
    pub const RED: u32 = 1 << 6;
    pub const PURPLE: u32 = 1 << 7;
    pub const BLUE: u32 = 1 << 8;
    pub const CYAN: u32 = 1 << 9;
    pub const GREEN: u32 = 1 << 10;
    pub const YELLOW: u32 = 1 << 11;
    pub const ORANGE: u32 = 1 << 12;
    pub const COLORFUL: u32 = 1 << 13;
    pub const RAINBOW: u32 = 1 << 14;
    pub const EMPTY: u32 = 1 << 15;
    pub const NO_BULLETS: u32 = 1 << 16;
    pub const SHOW_LONELY: u32 = 1 << 17;
    pub const SHOW_MISS: u32 = 1 << 18;
    pub const SHOW_COUNTER_FLASH: u32 = 1 << 19;

    fn read(b: &[u8]) -> Option<Self> {
        if b.len() < 0x20 {
            return None;
        }
        Some(Self {
            final_score: i32::from_le_bytes(b[0..4].try_into().ok()?),
            base_score: i32::from_le_bytes(b[4..8].try_into().ok()?),
            captured_bullet_count: i32::from_le_bytes(b[8..12].try_into().ok()?),
            nearby_target_count: i32::from_le_bytes(b[12..16].try_into().ok()?),
            nearby_target_bonus: i32::from_le_bytes(b[16..20].try_into().ok()?),
            enemy_distance_multiplier: f32::from_le_bytes(b[20..24].try_into().ok()?),
            boss_rate_multiplier: f32::from_le_bytes(b[24..28].try_into().ok()?),
            flag_bits: u32::from_le_bytes(b[28..32].try_into().ok()?),
        })
    }

    fn write(&self, out: &mut [u8]) {
        out[0..4].copy_from_slice(&self.final_score.to_le_bytes());
        out[4..8].copy_from_slice(&self.base_score.to_le_bytes());
        out[8..12].copy_from_slice(&self.captured_bullet_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.nearby_target_count.to_le_bytes());
        out[16..20].copy_from_slice(&self.nearby_target_bonus.to_le_bytes());
        out[20..24].copy_from_slice(&self.enemy_distance_multiplier.to_le_bytes());
        out[24..28].copy_from_slice(&self.boss_rate_multiplier.to_le_bytes());
        out[28..32].copy_from_slice(&self.flag_bits.to_le_bytes());
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneScoreRecord {
    pub record_header: ScoreRecordHeader,
    pub index: i32,
    pub score: i32,
    pub unknown_014: [u8; 4],
    pub score_breakdown: PhotoScoreBreakdown,
    pub unknown_038: [u8; 4],
    pub capture_time: i32,
    pub best_shot_checksum: i32,
    pub attempt_count: u32,
    pub high_score_slow_rate: f32,
    pub best_shot_slow_rate: f32,
    pub flag_bits: SceneScoreFlagBits,
    pub unknown_054: [u8; 0xc],
}

impl Default for SceneScoreRecord {
    fn default() -> Self {
        Self {
            record_header: ScoreRecordHeader::default(),
            index: 0,
            score: 0,
            unknown_014: [0; 4],
            score_breakdown: PhotoScoreBreakdown::default(),
            unknown_038: [0; 4],
            capture_time: 0,
            best_shot_checksum: 0,
            attempt_count: 0,
            high_score_slow_rate: 0.0,
            best_shot_slow_rate: 0.0,
            flag_bits: SceneScoreFlagBits(0),
            unknown_054: [0; 0xc],
        }
    }
}

impl SceneScoreRecord {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < SCENE_SCORE_RECORD_SIZE {
            return None;
        }
        let record_header = ScoreRecordHeader::read(b)?;
        let mut unknown_014 = [0u8; 4];
        unknown_014.copy_from_slice(&b[0x14..0x18]);
        let score_breakdown = PhotoScoreBreakdown::read(&b[0x18..0x38])?;
        let mut unknown_038 = [0u8; 4];
        unknown_038.copy_from_slice(&b[0x38..0x3c]);
        let mut unknown_054 = [0u8; 0xc];
        unknown_054.copy_from_slice(&b[0x54..0x60]);
        Some(Self {
            record_header,
            index: i32::from_le_bytes(b[0x0c..0x10].try_into().ok()?),
            score: i32::from_le_bytes(b[0x10..0x14].try_into().ok()?),
            unknown_014,
            score_breakdown,
            unknown_038,
            capture_time: i32::from_le_bytes(b[0x3c..0x40].try_into().ok()?),
            best_shot_checksum: i32::from_le_bytes(b[0x40..0x44].try_into().ok()?),
            attempt_count: u32::from_le_bytes(b[0x44..0x48].try_into().ok()?),
            high_score_slow_rate: f32::from_le_bytes(b[0x48..0x4c].try_into().ok()?),
            best_shot_slow_rate: f32::from_le_bytes(b[0x4c..0x50].try_into().ok()?),
            flag_bits: SceneScoreFlagBits(u32::from_le_bytes(b[0x50..0x54].try_into().ok()?)),
            unknown_054,
        })
    }

    pub fn to_bytes(&self) -> [u8; SCENE_SCORE_RECORD_SIZE] {
        let mut out = [0u8; SCENE_SCORE_RECORD_SIZE];
        self.record_header.write(&mut out[0..0x0c]);
        out[0x0c..0x10].copy_from_slice(&self.index.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&self.score.to_le_bytes());
        out[0x14..0x18].copy_from_slice(&self.unknown_014);
        self.score_breakdown.write(&mut out[0x18..0x38]);
        out[0x38..0x3c].copy_from_slice(&self.unknown_038);
        out[0x3c..0x40].copy_from_slice(&self.capture_time.to_le_bytes());
        out[0x40..0x44].copy_from_slice(&self.best_shot_checksum.to_le_bytes());
        out[0x44..0x48].copy_from_slice(&self.attempt_count.to_le_bytes());
        out[0x48..0x4c].copy_from_slice(&self.high_score_slow_rate.to_le_bytes());
        out[0x4c..0x50].copy_from_slice(&self.best_shot_slow_rate.to_le_bytes());
        out[0x50..0x54].copy_from_slice(&self.flag_bits.0.to_le_bytes());
        out[0x54..0x60].copy_from_slice(&self.unknown_054);
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreProfileRecord {
    pub record_header: ScoreRecordHeader,
    pub replay_name: [u8; 9],
    pub unknown_015: u8,
    pub last_selected_group: i16,
    pub last_selected_scene: i16,
    pub replay_labels: [u8; 0x408],
    pub tail: [u8; 0x36],
}

impl Default for ScoreProfileRecord {
    fn default() -> Self {
        Self {
            record_header: ScoreRecordHeader::default(),
            replay_name: *b"        \0",
            unknown_015: 0,
            last_selected_group: 0,
            last_selected_scene: 0,
            replay_labels: [0; 0x408],
            tail: [0; 0x36],
        }
    }
}

impl ScoreProfileRecord {
    /// `ScoreProfileRecord::Initialize` (0x4353?): fills header and the 512
    /// random u16 words (consuming the global RNG).
    pub fn initialize(&mut self, rng: &mut Rng) {
        self.record_header = ScoreRecordHeader {
            magic: SCORE_PROFILE_RECORD_MAGIC,
            version: SCORE_PROFILE_RECORD_VERSION,
            size: SCORE_PROFILE_RECORD_SIZE as u32,
            checksum: 0,
        };
        self.replay_name = *b"        \0";
        self.unknown_015 = 0;
        self.last_selected_group = 0;
        self.last_selected_scene = 0;
        self.replay_labels = [0; 0x408];
        self.tail = [0; 0x36];
        for i in 0..512 {
            let v = rng.next_u16();
            let off = 8 + i * 2;
            self.replay_labels[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < SCORE_PROFILE_RECORD_SIZE {
            return None;
        }
        let record_header = ScoreRecordHeader::read(b)?;
        let mut replay_name = [0u8; 9];
        replay_name.copy_from_slice(&b[0x0c..0x15]);
        let mut replay_labels = [0u8; 0x408];
        replay_labels.copy_from_slice(&b[0x1a..0x422]);
        let mut tail = [0u8; 0x36];
        tail.copy_from_slice(&b[0x422..0x458]);
        Some(Self {
            record_header,
            replay_name,
            unknown_015: b[0x15],
            last_selected_group: i16::from_le_bytes([b[0x16], b[0x17]]),
            last_selected_scene: i16::from_le_bytes([b[0x18], b[0x19]]),
            replay_labels,
            tail,
        })
    }

    pub fn to_bytes(&self) -> [u8; SCORE_PROFILE_RECORD_SIZE] {
        let mut out = [0u8; SCORE_PROFILE_RECORD_SIZE];
        self.record_header.write(&mut out[0..0x0c]);
        out[0x0c..0x15].copy_from_slice(&self.replay_name);
        out[0x15] = self.unknown_015;
        out[0x16..0x18].copy_from_slice(&self.last_selected_group.to_le_bytes());
        out[0x18..0x1a].copy_from_slice(&self.last_selected_scene.to_le_bytes());
        out[0x1a..0x422].copy_from_slice(&self.replay_labels);
        out[0x422..0x458].copy_from_slice(&self.tail);
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreFileHeader {
    pub magic: u32,
    pub file_size: u32,
    pub version: u16,
    pub unknown_00a: u16,
    pub writer_game_version: u32,
    pub compressed_size: i32,
    pub uncompressed_size: i32,
}

impl Default for ScoreFileHeader {
    fn default() -> Self {
        Self {
            magic: SCORE_FILE_MAGIC,
            file_size: 0,
            version: SCORE_FILE_VERSION,
            unknown_00a: 0,
            writer_game_version: SCORE_FILE_GAME_VERSION_102A,
            compressed_size: 0,
            uncompressed_size: 0,
        }
    }
}

impl ScoreFileHeader {
    pub fn parse(b: &[u8]) -> Option<Self> {
        if b.len() < SCORE_FILE_HEADER_SIZE {
            return None;
        }
        Some(Self {
            magic: u32::from_le_bytes(b[0..4].try_into().ok()?),
            file_size: u32::from_le_bytes(b[4..8].try_into().ok()?),
            version: u16::from_le_bytes([b[8], b[9]]),
            unknown_00a: u16::from_le_bytes([b[10], b[11]]),
            writer_game_version: u32::from_le_bytes(b[12..16].try_into().ok()?),
            compressed_size: i32::from_le_bytes(b[16..20].try_into().ok()?),
            uncompressed_size: i32::from_le_bytes(b[20..24].try_into().ok()?),
        })
    }

    pub fn to_bytes(&self) -> [u8; SCORE_FILE_HEADER_SIZE] {
        let mut out = [0u8; SCORE_FILE_HEADER_SIZE];
        out[0..4].copy_from_slice(&self.magic.to_le_bytes());
        out[4..8].copy_from_slice(&self.file_size.to_le_bytes());
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.unknown_00a.to_le_bytes());
        out[12..16].copy_from_slice(&self.writer_game_version.to_le_bytes());
        out[16..20].copy_from_slice(&self.compressed_size.to_le_bytes());
        out[20..24].copy_from_slice(&self.uncompressed_size.to_le_bytes());
        out
    }
}

/// Check `CalculateAlignedChecksum(record) - checksum == checksum`.
fn record_checksum_matches(bytes: &[u8], stored: i32) -> bool {
    let sum = calculate_aligned_checksum(bytes);
    sum.wrapping_sub(stored) == stored
}

/// `ResultSaveData`: in-memory profile, scene score records and best shots.
#[derive(Clone, Debug)]
pub struct ResultSaveData {
    pub file_header: ScoreFileHeader,
    pub profile: ScoreProfileRecord,
    pub score_entries: Vec<SceneScoreRecord>,
    pub best_shot_records: Vec<ResultBestShotRecord>,
}

impl Default for ResultSaveData {
    fn default() -> Self {
        Self::new(&mut Rng::default())
    }
}

impl ResultSaveData {
    pub fn new(rng: &mut Rng) -> Self {
        let mut profile = ScoreProfileRecord::default();
        profile.initialize(rng);
        Self {
            file_header: ScoreFileHeader::default(),
            profile,
            score_entries: vec![SceneScoreRecord::default(); RESULT_SAVE_SLOT_COUNT],
            best_shot_records: vec![ResultBestShotRecord::default(); RESULT_SAVE_SLOT_COUNT],
        }
    }

    /// `ParseScoreFile` (0x4356F0): `data == None` means missing file.
    pub fn parse_score_file(data: Option<&[u8]>, rng: &mut Rng) -> Self {
        let mut save = Self::new(rng);
        let Some(data) = data else {
            return save;
        };
        let Some(header) = ScoreFileHeader::parse(data) else {
            return save;
        };
        if header.magic != SCORE_FILE_MAGIC || header.version != SCORE_FILE_VERSION {
            save.file_header = ScoreFileHeader::default();
            return save;
        }
        let Some(size) = usize::try_from(header.compressed_size).ok() else {
            save.file_header = ScoreFileHeader::default();
            return save;
        };
        if SCORE_FILE_HEADER_SIZE + size > data.len() || size == 0 {
            save.file_header = ScoreFileHeader::default();
            return save;
        }
        let mut payload = data[SCORE_FILE_HEADER_SIZE..SCORE_FILE_HEADER_SIZE + size].to_vec();
        let cipher = crate::formats::crypt::Cipher {
            limit: size,
            ..SCORE_PAYLOAD_CIPHER
        };
        if crate::formats::crypt::decrypt(&mut payload, cipher).is_err() {
            return save;
        }
        let uncompressed = header.uncompressed_size.max(0) as usize;
        let Ok(records) = lzss::decompress(&payload, uncompressed.saturating_mul(4)) else {
            return save;
        };
        save.file_header = header;
        let mut cursor = 0usize;
        let mut failed = false;
        while cursor + SCORE_RECORD_HEADER_SIZE <= records.len() {
            let Some(hdr) = ScoreRecordHeader::read(&records[cursor..]) else {
                failed = true;
                break;
            };
            let rec_size = hdr.size as usize;
            if rec_size < SCORE_RECORD_HEADER_SIZE || cursor + rec_size > records.len() {
                failed = true;
                break;
            }
            let slice = &records[cursor..cursor + rec_size];
            if hdr.magic == SCENE_SCORE_RECORD_MAGIC {
                if hdr.version == SCENE_SCORE_RECORD_VERSION
                    && rec_size >= SCENE_SCORE_RECORD_SIZE
                    && record_checksum_matches(&slice[..SCENE_SCORE_RECORD_SIZE], hdr.checksum)
                    && let Some(rec) = SceneScoreRecord::parse(slice)
                    && (0..RESULT_SAVE_SLOT_COUNT).contains(&(rec.index as usize))
                {
                    save.score_entries[rec.index as usize] = rec;
                }
            } else if hdr.magic == SCORE_PROFILE_RECORD_MAGIC {
                if hdr.version == SCORE_PROFILE_RECORD_VERSION
                    && rec_size >= SCORE_PROFILE_RECORD_SIZE
                    && record_checksum_matches(&slice[..SCORE_PROFILE_RECORD_SIZE], hdr.checksum)
                    && let Some(profile) = ScoreProfileRecord::parse(slice)
                {
                    save.profile = profile;
                }
            } else {
                failed = true;
                break;
            }
            cursor += rec_size;
        }
        if failed {
            save.file_header = ScoreFileHeader::default();
            let mut fresh = Self::new(rng);
            fresh.profile = save.profile;
            save = fresh;
        }
        save
    }

    /// `ResultSaveData::WriteBestShotData` partial: serializes the score file
    /// and, if `selected_scene` has a valid pending best shot, the bestshot
    /// file bytes `(relative_path, bytes)`. Returns `(score_bytes, Option<...>)`.
    pub fn serialize_score_file(
        &mut self,
        selected_scene: Option<&crate::core::scene::SceneDef>,
        best_shot_bytes: Option<Vec<u8>>,
    ) -> (Vec<u8>, Option<(String, Vec<u8>)>) {
        let mut best_shot_out = None;
        if let Some(scene) = selected_scene {
            let idx = scene.score_entry_index;
            if self.best_shot_records[idx].valid != 0 {
                let rec = &mut self.best_shot_records[idx];
                let pixel_len =
                    rec.width as usize * rec.height as usize * rec.bytes_per_pixel as usize;
                let pixels = best_shot_bytes
                    .or_else(|| rec.pixel_data.clone())
                    .unwrap_or_default();
                if pixels.len() >= pixel_len {
                    let entry = &mut self.score_entries[idx];
                    entry.record_header.magic = SCENE_SCORE_RECORD_MAGIC;
                    entry.best_shot_checksum = calculate_aligned_checksum(&rec.prefix_bytes())
                        .wrapping_add(calculate_aligned_checksum(&rec.comment))
                        .wrapping_add(calculate_aligned_checksum(&pixels[..pixel_len]));
                    let path = if scene.group != SCENE_EXTRA_GROUP {
                        format!(
                            "bestshot/bs_{:02}_{}.dat",
                            scene.group + 1,
                            scene.scene + 1
                        )
                    } else {
                        format!("bestshot/bs_ex_{}.dat", scene.scene + 1)
                    };
                    let compressed = lzss::compress(&pixels[..pixel_len]);
                    let mut file = Vec::with_capacity(RESULT_BEST_SHOT_FILE_HEADER_WITH_COMMENT_SIZE + compressed.len());
                    let mut hdr = rec.prefix_bytes();
                    hdr[0..4].copy_from_slice(&RESULT_BEST_SHOT_FILE_MAGIC.to_le_bytes());
                    hdr[4] = 2; // comment + compressed pixels
                    file.extend_from_slice(&hdr);
                    file.extend_from_slice(&rec.comment);
                    file.extend_from_slice(&compressed);
                    best_shot_out = Some((path, file));
                    rec.valid = 0;
                    rec.components_loaded = 0;
                    rec.raw_file_data = None;
                    rec.pixel_data = None;
                }
            }
        }

        let mut stream = Vec::new();
        for (i, entry) in self.score_entries.iter_mut().enumerate() {
            if entry.record_header.magic == SCENE_SCORE_RECORD_MAGIC {
                entry.index = i as i32;
                entry.record_header.size = SCENE_SCORE_RECORD_SIZE as u32;
                entry.record_header.checksum = 0;
                let raw = entry.to_bytes();
                let checksum = calculate_aligned_checksum(&raw);
                entry.record_header.checksum = checksum;
                stream.extend_from_slice(&entry.to_bytes());
            }
        }
        self.profile.record_header.checksum = 0;
        let raw_profile = self.profile.to_bytes();
        self.profile.record_header.checksum = calculate_aligned_checksum(&raw_profile);
        stream.extend_from_slice(&self.profile.to_bytes());

        let compressed = lzss::compress(&stream);
        let mut encrypted = compressed.clone();
        let cipher = crate::formats::crypt::Cipher {
            limit: encrypted.len(),
            ..SCORE_PAYLOAD_CIPHER
        };
        let _ = crate::formats::crypt::encrypt(&mut encrypted, cipher);
        self.file_header.magic = SCORE_FILE_MAGIC;
        self.file_header.version = SCORE_FILE_VERSION;
        self.file_header.writer_game_version = SCORE_FILE_GAME_VERSION_102A;
        self.file_header.uncompressed_size = stream.len() as i32;
        self.file_header.compressed_size = encrypted.len() as i32;
        self.file_header.file_size = (SCORE_FILE_HEADER_SIZE + encrypted.len()) as u32;
        let mut out = Vec::with_capacity(SCORE_FILE_HEADER_SIZE + encrypted.len());
        out.extend_from_slice(&self.file_header.to_bytes());
        out.extend_from_slice(&encrypted);
        (out, best_shot_out)
    }

    pub fn reset_best_shot_record(&mut self, index: usize) {
        if let Some(rec) = self.best_shot_records.get_mut(index) {
            rec.raw_file_data = None;
            rec.pixel_data = None;
            rec.components_loaded = 0;
            rec.valid = 0;
        }
    }

    /// `LoadBestShotForScene` (0x41CD?): decodes `bestshot/bs_...dat` bytes
    /// into the record's pixel buffer and validates the stored checksum.
    pub fn load_best_shot_for_scene(
        &mut self,
        group: usize,
        scene: usize,
        file_bytes: Option<&[u8]>,
    ) -> bool {
        let Some(def) = crate::core::scene::scene_def(group, scene) else {
            return false;
        };
        let idx = def.score_entry_index;
        if self.score_entries[idx].capture_time == 0 {
            return false;
        }
        self.reset_best_shot_record(idx);
        let Some(data) = file_bytes else {
            self.score_entries[idx].score_breakdown.final_score = 0;
            self.score_entries[idx].capture_time = 0;
            return false;
        };
        if data.len() < RESULT_BEST_SHOT_FILE_HEADER_SIZE {
            return false;
        }
        let mut raw = data.to_vec();
        let rec = &mut self.best_shot_records[idx];
        rec.raw_file_data = Some(raw.clone());
        let hdr = &data[..RESULT_BEST_SHOT_FILE_HEADER_SIZE];
        rec.magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap_or_default());
        rec.payload_format = hdr[4];
        rec.bytes_per_pixel = hdr[5];
        rec.group = u16::from_le_bytes([hdr[6], hdr[7]]);
        rec.scene = u16::from_le_bytes([hdr[8], hdr[9]]);
        rec.writer_game_version = u16::from_le_bytes([hdr[10], hdr[11]]);
        rec.width = u16::from_le_bytes([hdr[12], hdr[13]]);
        rec.height = u16::from_le_bytes([hdr[14], hdr[15]]);
        rec.score = i32::from_le_bytes(hdr[16..20].try_into().unwrap_or_default());
        rec.slow_rate = f32::from_le_bytes(hdr[20..24].try_into().unwrap_or_default());
        let pixel_len =
            rec.width as usize * rec.height as usize * rec.bytes_per_pixel as usize;
        let (comment, payload) = if rec.payload_format == 1 {
            rec.comment.fill(0);
            (None, &data[RESULT_BEST_SHOT_FILE_HEADER_SIZE..])
        } else {
            if data.len() < RESULT_BEST_SHOT_FILE_HEADER_WITH_COMMENT_SIZE {
                return false;
            }
            rec.comment.resize(RESULT_BEST_SHOT_COMMENT_SIZE, 0);
            rec.comment.copy_from_slice(
                &data[RESULT_BEST_SHOT_FILE_HEADER_SIZE..RESULT_BEST_SHOT_FILE_HEADER_WITH_COMMENT_SIZE],
            );
            (
                Some(rec.comment.clone()),
                &data[RESULT_BEST_SHOT_FILE_HEADER_WITH_COMMENT_SIZE..],
            )
        };
        let _ = comment;
        let Ok(pixels) = lzss::decompress(payload, pixel_len) else {
            return false;
        };
        if pixels.len() < pixel_len {
            return false;
        }
        rec.pixel_data = Some(pixels[..pixel_len].to_vec());
        let checksum = calculate_aligned_checksum(&rec.prefix_bytes())
            .wrapping_add(calculate_aligned_checksum(&rec.comment))
            .wrapping_add(calculate_aligned_checksum(rec.pixel_data.as_deref().unwrap_or(&[])));
        if self.score_entries[idx].best_shot_checksum != checksum {
            log::debug!("Best Shot Sum Check Error");
            rec.components_loaded = 0;
            false
        } else {
            rec.components_loaded = 1;
            // Keep raw data around like the original record owner.
            raw.clear();
            true
        }
    }

    /// `IsSceneGroupUnlocked` (0x456?).
    pub fn is_scene_group_unlocked(&self, group: usize) -> bool {
        if group == 0 {
            return true;
        }
        if group >= SCENE_GROUP_COUNT {
            return false;
        }
        let total_score: i32 = self.score_entries.iter().map(|e| e.score).sum();
        let attempts = self.get_scene_group_attempt_count(group - 1);
        let captured = self.count_captured_scenes();
        let in_group = self.count_captured_scenes_in_group(group - 1);
        !((total_score < scene_unlock_score_requirement(group)
            || (attempts < SCENE_GROUP_UNLOCK_ATTEMPTS))
            && (captured < SCENE_UNLOCK_CAPTURE_REQUIREMENTS[group] as usize)
            && (in_group < SCENE_UNLOCK_GROUP_CAPTURE_REQUIREMENTS[group] as usize))
    }

    pub fn find_highest_unlocked_scene_group(&self) -> usize {
        let mut group = 1;
        while group < SCENE_GROUP_COUNT {
            if !self.is_scene_group_unlocked(group) {
                break;
            }
            group += 1;
        }
        group - 1
    }

    pub fn count_captured_scenes(&self) -> usize {
        SCENE_DEFINITIONS
            .iter()
            .filter(|d| self.score_entries[d.score_entry_index].flag_bits.captured())
            .count()
    }

    pub fn count_captured_scenes_in_group(&self, group: usize) -> usize {
        if group >= SCENE_GROUP_COUNT {
            return 0;
        }
        scene_groups()[group]
            .iter()
            .filter(|d| self.score_entries[d.score_entry_index].flag_bits.captured())
            .count()
    }

    pub fn get_scene_group_attempt_count(&self, group: usize) -> u32 {
        if group >= SCENE_GROUP_COUNT {
            return 0;
        }
        scene_groups()[group]
            .iter()
            .map(|d| self.score_entries[d.score_entry_index].attempt_count)
            .sum()
    }

    /// `ResultSaveData::LoadScenePreviewTexture` data conversion: returns an
    /// RGBA8 256x192 preview image from the decoded best shot pixels.
    pub fn scene_preview_rgba(&self, scene_index: usize) -> Vec<u8> {
        let mut out = vec![0u8; 256 * 192 * 4];
        let Some(rec) = self.best_shot_records.get(scene_index) else {
            return out;
        };
        if rec.components_loaded == 0 {
            return out;
        }
        let Some(pixels) = rec.pixel_data.as_ref() else {
            return out;
        };
        let w = rec.width as usize;
        let h = rec.height as usize;
        let bpp = rec.bytes_per_pixel as usize;
        for y in 0..192usize.min(h) {
            for x in 0..256usize.min(w) {
                let src = (y * w + x) * bpp;
                let dst = (y * 256 + x) * 4;
                match bpp {
                    3 => {
                        if src + 3 <= pixels.len() {
                            // D3DFMT_R8G8B8 memory is BGR in D3D8.
                            out[dst] = pixels[src + 2];
                            out[dst + 1] = pixels[src + 1];
                            out[dst + 2] = pixels[src];
                            out[dst + 3] = 0xff;
                        }
                    }
                    2 => {
                        if src + 2 <= pixels.len() {
                            let v = u16::from_le_bytes([pixels[src], pixels[src + 1]]);
                            let a = (v >> 12) & 0xf;
                            let r = (v >> 8) & 0xf;
                            let g = (v >> 4) & 0xf;
                            let b = v & 0xf;
                            out[dst] = (r * 17) as u8;
                            out[dst + 1] = (g * 17) as u8;
                            out[dst + 2] = (b * 17) as u8;
                            out[dst + 3] = (a * 17) as u8;
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}

fn scene_unlock_score_requirement(group: usize) -> i32 {
    // Populated from mission data at startup; zero means the requirement is
    // always met unless the attempt/capture gates block.
    let _ = group;
    0
}

#[derive(Clone, Debug)]
pub struct ResultBestShotRecord {
    pub magic: u32,
    pub payload_format: u8,
    pub bytes_per_pixel: u8,
    pub group: u16,
    pub scene: u16,
    pub writer_game_version: u16,
    pub width: u16,
    pub height: u16,
    pub score: i32,
    pub slow_rate: f32,
    pub comment: Vec<u8>,
    pub valid: u8,
    pub components_loaded: u8,
    pub unknown_06a: [u8; 2],
    pub photo_index: i32,
    pub raw_file_data: Option<Vec<u8>>,
    pub pixel_data: Option<Vec<u8>>,
}

impl Default for ResultBestShotRecord {
    fn default() -> Self {
        Self {
            magic: 0,
            payload_format: 0,
            bytes_per_pixel: 0,
            group: 0,
            scene: 0,
            writer_game_version: 0,
            width: 0,
            height: 0,
            score: 0,
            slow_rate: 0.0,
            comment: vec![0u8; RESULT_BEST_SHOT_COMMENT_SIZE],
            valid: 0,
            components_loaded: 0,
            unknown_06a: [0; 2],
            photo_index: 0,
            raw_file_data: None,
            pixel_data: None,
        }
    }
}

impl ResultBestShotRecord {
    fn prefix_bytes(&self) -> Vec<u8> {
        let mut out = vec![0u8; RESULT_BEST_SHOT_FILE_HEADER_SIZE];
        out[0..4].copy_from_slice(&self.magic.to_le_bytes());
        out[4] = self.payload_format;
        out[5] = self.bytes_per_pixel;
        out[6..8].copy_from_slice(&self.group.to_le_bytes());
        out[8..10].copy_from_slice(&self.scene.to_le_bytes());
        out[10..12].copy_from_slice(&self.writer_game_version.to_le_bytes());
        out[12..14].copy_from_slice(&self.width.to_le_bytes());
        out[14..16].copy_from_slice(&self.height.to_le_bytes());
        out[16..20].copy_from_slice(&self.score.to_le_bytes());
        out[20..24].copy_from_slice(&self.slow_rate.to_le_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_and_bestshot_roundtrip() {
        let mut rng = Rng::seeded(1234);
        let mut save = ResultSaveData::new(&mut rng);
        save.score_entries[0].record_header.magic = SCENE_SCORE_RECORD_MAGIC;
        save.score_entries[0].record_header.version = SCENE_SCORE_RECORD_VERSION;
        save.score_entries[0].record_header.size = SCENE_SCORE_RECORD_SIZE as u32;
        save.score_entries[0].score = 4321;
        save.score_entries[0].capture_time = 12345;
        save.score_entries[0].flag_bits.set_captured(true);
        save.score_entries[0].attempt_count = 7;

        save.best_shot_records[0].valid = 1;
        save.best_shot_records[0].magic = RESULT_BEST_SHOT_FILE_MAGIC;
        save.best_shot_records[0].payload_format = 2;
        save.best_shot_records[0].bytes_per_pixel = 2;
        save.best_shot_records[0].width = 4;
        save.best_shot_records[0].height = 4;
        save.best_shot_records[0].score = 999;
        save.best_shot_records[0].comment = vec![b'A'; 0x50];
        save.best_shot_records[0].pixel_data = Some(vec![0x12; 4 * 4 * 2]);

        let scene = crate::core::scene::scene_def(0, 0).expect("scene");
        let (score_bytes, bestshot) = save.serialize_score_file(Some(scene), None);
        let (path, best_bytes) = bestshot.expect("bestshot");
        assert!(path.contains("bs_01_1.dat"));

        let mut rng2 = Rng::seeded(99);
        let mut loaded = ResultSaveData::parse_score_file(Some(&score_bytes), &mut rng2);
        assert_eq!(loaded.score_entries[0].score, 4321);
        assert_eq!(loaded.score_entries[0].capture_time, 12345);
        assert!(loaded.score_entries[0].flag_bits.captured());
        assert!(loaded.load_best_shot_for_scene(0, 0, Some(&best_bytes)));
        assert_eq!(loaded.best_shot_records[0].width, 4);
        assert_eq!(loaded.best_shot_records[0].score, 999);
        assert_eq!(
            loaded.best_shot_records[0].pixel_data.as_deref(),
            Some(&[0x12u8; 32][..])
        );
    }
}
