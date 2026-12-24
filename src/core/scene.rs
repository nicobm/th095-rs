//! Scene catalog and `mission.msg` metadata (`SceneData.hpp`,
//! `SceneSelect.cpp`).

use crate::formats::reader::u32_at;
use crate::formats::sjis;

pub const SCENE_GROUP_COUNT: usize = 12;
pub const SCENE_EXTRA_GROUP: usize = 10;
pub const RESULT_SAVE_SLOT_COUNT: usize = 120;
pub const SCENE_SPECIAL_ENTRY_COUNT: usize = 10;
pub const SCENE_TEXT_LINE_BYTES: usize = 0x40;
pub const SCENE_PREVIEW_COLUMN_COUNT: usize = 3;

pub const SCENE_GROUP_COUNTS: [usize; SCENE_GROUP_COUNT] =
    [6, 6, 8, 9, 8, 8, 8, 8, 8, 8, 8, 8];

pub const SCENE_UNLOCK_CAPTURE_REQUIREMENTS: [i32; SCENE_GROUP_COUNT] =
    [0, 4, 8, 14, 20, 25, 30, 35, 40, 45, 66, 99];

pub const SCENE_UNLOCK_GROUP_CAPTURE_REQUIREMENTS: [i32; SCENE_GROUP_COUNT] =
    [0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 66, 99];

pub const SCENE_GROUP_UNLOCK_ATTEMPTS: u32 = 10000;

/// Photo-front music title script variants (`PhotoFrontMusicTitle`).
pub const PHOTO_FRONT_TITLE_WIND_TOUR: i32 = 0;
pub const PHOTO_FRONT_TITLE_BLACK_EYES: i32 = 1;
pub const PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT: i32 = 2;
pub const PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO: i32 = 3;
pub const PHOTO_FRONT_TITLE_WIND_GOD_GIRL: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneDef {
    pub score_entry_index: usize,
    pub group: usize,
    pub scene: usize,
    pub stage_data_path: &'static str,
    pub enemy_anm_path: &'static str,
    pub enemy_ecl_path: &'static str,
    pub music_path: &'static str,
    pub front_script_index: i32,
    pub group_preview_asset_selector: i8,
    pub scene_preview_asset_selector: i8,
    pub score_requirement: i32,
    pub face_asset_index: i8,
}

impl SceneDef {
    #[allow(clippy::too_many_arguments)]
    const fn new(
        score_entry_index: usize,
        group: usize,
        scene: usize,
        stage_data_path: &'static str,
        enemy_anm_path: &'static str,
        enemy_ecl_path: &'static str,
        music_path: &'static str,
        front_script_index: i32,
        group_preview_asset_selector: i8,
        scene_preview_asset_selector: i8,
    ) -> Self {
        Self {
            score_entry_index,
            group,
            scene,
            stage_data_path,
            enemy_anm_path,
            enemy_ecl_path,
            music_path,
            front_script_index,
            group_preview_asset_selector,
            scene_preview_asset_selector,
            score_requirement: 0,
            face_asset_index: 0,
        }
    }
}

macro_rules! scene {
    ($si:expr, $g:expr, $s:expr, $stage:literal, $anm:literal, $ecl:literal, $bgm:literal, $front:expr, $gp:expr, $sp:expr) => {
        SceneDef::new($si, $g, $s, $stage, $anm, $ecl, $bgm, $front, $gp, $sp)
    };
}

/// The 93 target-observed scene definitions in contiguous group order.
pub const SCENE_DEFINITIONS: [SceneDef; 93] = [
    // group 0
    scene!(0, 0, 0, "world01.std", "enm1.anm", "ecl1_a.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 1, 3),
    scene!(1, 0, 1, "world01.std", "enm2.anm", "ecl2_a.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 2, 3),
    scene!(2, 0, 2, "world01.std", "enm1.anm", "ecl1_b.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 1, 5),
    scene!(3, 0, 3, "world01.std", "enm2.anm", "ecl2_b.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 2, 4),
    scene!(4, 0, 4, "world01.std", "enm1.anm", "ecl1_c.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 1, 5),
    scene!(5, 0, 5, "world01.std", "enm2.anm", "ecl2_c.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 2, 5),
    // group 1
    scene!(10, 1, 0, "world02.std", "enm3.anm", "ecl3_a.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 3, 5),
    scene!(11, 1, 1, "world02.std", "enm4.anm", "ecl4_a.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 4, 4),
    scene!(12, 1, 2, "world02.std", "enm3.anm", "ecl3_b.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 3, 5),
    scene!(13, 1, 3, "world02.std", "enm4.anm", "ecl4_b.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 4, 4),
    scene!(14, 1, 4, "world02.std", "enm3.anm", "ecl3_c.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 3, 5),
    scene!(15, 1, 5, "world02.std", "enm4.anm", "ecl4_c.ecl", "bgm/th095_01.wav", PHOTO_FRONT_TITLE_WIND_TOUR, 4, 5),
    // group 2
    scene!(20, 2, 0, "world03.std", "enm6.anm", "ecl6_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 6, 5),
    scene!(21, 2, 1, "world03.std", "enm5.anm", "ecl5_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 5, 5),
    scene!(22, 2, 2, "world03.std", "enm6.anm", "ecl6_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 6, 5),
    scene!(23, 2, 3, "world03.std", "enm5.anm", "ecl5_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 5, 6),
    scene!(24, 2, 4, "world03.std", "enm6.anm", "ecl6_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 6, 5),
    scene!(25, 2, 5, "world03.std", "enm5.anm", "ecl5_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 5, 7),
    scene!(26, 2, 6, "world03.std", "enm6.anm", "ecl6_d.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 6, 5),
    scene!(27, 2, 7, "world03.std", "enm5.anm", "ecl5_d.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 5, 4),
    // group 3
    scene!(30, 3, 0, "world04.std", "enm7.anm", "ecl7_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 7, 4),
    scene!(31, 3, 1, "world04.std", "enm9.anm", "ecl9_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 9, 6),
    scene!(32, 3, 2, "world04.std", "enm8.anm", "ecl8_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 8, 5),
    scene!(33, 3, 3, "world04.std", "enm7.anm", "ecl7_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 7, 6),
    scene!(34, 3, 4, "world04.std", "enm9.anm", "ecl9_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 9, 5),
    scene!(35, 3, 5, "world04.std", "enm7.anm", "ecl7_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 7, 6),
    scene!(36, 3, 6, "world04.std", "enm9.anm", "ecl9_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 9, 6),
    scene!(37, 3, 7, "world04.std", "enm8.anm", "ecl8_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 8, 6),
    scene!(38, 3, 8, "world04.std", "enm7.anm", "ecl7_d.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 7, 5),
    // group 4
    scene!(40, 4, 0, "world05.std", "enm10.anm", "ecl10_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 10, 5),
    scene!(41, 4, 1, "world05.std", "enm11.anm", "ecl11_a.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 11, 5),
    scene!(42, 4, 2, "world05.std", "enm10.anm", "ecl10_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 10, 5),
    scene!(43, 4, 3, "world05.std", "enm11.anm", "ecl11_b.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 11, 5),
    scene!(44, 4, 4, "world05.std", "enm10.anm", "ecl10_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 10, 6),
    scene!(45, 4, 5, "world05.std", "enm11.anm", "ecl11_c.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 11, 5),
    scene!(46, 4, 6, "world05.std", "enm10.anm", "ecl10_d.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 10, 7),
    scene!(47, 4, 7, "world05.std", "enm11.anm", "ecl11_d.ecl", "bgm/th095_02.wav", PHOTO_FRONT_TITLE_BLACK_EYES, 11, 6),
    // group 5
    scene!(50, 5, 0, "world06.std", "enm12.anm", "ecl12_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 12, 8),
    scene!(51, 5, 1, "world06.std", "enm13.anm", "ecl13_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 13, 4),
    scene!(52, 5, 2, "world06.std", "enm12.anm", "ecl12_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 12, 5),
    scene!(53, 5, 3, "world06.std", "enm13.anm", "ecl13_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 13, 3),
    scene!(54, 5, 4, "world06.std", "enm12.anm", "ecl12_c.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 12, 7),
    scene!(55, 5, 5, "world06.std", "enm13.anm", "ecl13_c.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 13, 5),
    scene!(56, 5, 6, "world06.std", "enm12.anm", "ecl12_d.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 12, 5),
    scene!(57, 5, 7, "world06.std", "enm13.anm", "ecl13_d.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 13, 5),
    // group 6
    scene!(60, 6, 0, "world07.std", "enm14.anm", "ecl14_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 14, 9),
    scene!(61, 6, 1, "world07.std", "enm15.anm", "ecl15_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 15, 3),
    scene!(62, 6, 2, "world07.std", "enm14.anm", "ecl14_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 14, 5),
    scene!(63, 6, 3, "world07.std", "enm15.anm", "ecl15_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 15, 7),
    scene!(64, 6, 4, "world07.std", "enm14.anm", "ecl14_c.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 14, 6),
    scene!(65, 6, 5, "world07.std", "enm15.anm", "ecl15_c.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 15, 7),
    scene!(66, 6, 6, "world07.std", "enm14.anm", "ecl14_d.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 14, 5),
    scene!(67, 6, 7, "world07.std", "enm15.anm", "ecl15_d.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 15, 7),
    // group 7
    scene!(70, 7, 0, "world08.std", "enm16.anm", "ecl16_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 16, 6),
    scene!(71, 7, 1, "world08.std", "enm17.anm", "ecl17_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 17, 7),
    scene!(72, 7, 2, "world08.std", "enm16.anm", "ecl16_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 16, 6),
    scene!(73, 7, 3, "world08.std", "enm17.anm", "ecl17_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 17, 7),
    scene!(74, 7, 4, "world08.std", "enm16.anm", "ecl16_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 16, 7),
    scene!(75, 7, 5, "world08.std", "enm17.anm", "ecl17_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 17, 10),
    scene!(76, 7, 6, "world08.std", "enm16.anm", "ecl16_d.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 16, 8),
    scene!(77, 7, 7, "world08.std", "enm17.anm", "ecl17_d.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 17, 4),
    // group 8
    scene!(80, 8, 0, "world09.std", "enm18.anm", "ecl18_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 18, 6),
    scene!(81, 8, 1, "world09.std", "enm19.anm", "ecl19_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 19, 6),
    scene!(82, 8, 2, "world09.std", "enm18.anm", "ecl18_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 18, 7),
    scene!(83, 8, 3, "world09.std", "enm19.anm", "ecl19_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 19, 6),
    scene!(84, 8, 4, "world09.std", "enm18.anm", "ecl18_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 18, 6),
    scene!(85, 8, 5, "world09.std", "enm19.anm", "ecl19_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 19, 7),
    scene!(86, 8, 6, "world09.std", "enm18.anm", "ecl18_d.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 18, 8),
    scene!(87, 8, 7, "world09.std", "enm19.anm", "ecl19_d.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 19, 7),
    // group 9
    scene!(90, 9, 0, "world10.std", "enm20.anm", "ecl20_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 20, 8),
    scene!(91, 9, 1, "world10.std", "enm21.anm", "ecl21_a.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 21, 6),
    scene!(92, 9, 2, "world10.std", "enm20.anm", "ecl20_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 20, 6),
    scene!(93, 9, 3, "world10.std", "enm21.anm", "ecl21_b.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 21, 10),
    scene!(94, 9, 4, "world10.std", "enm20.anm", "ecl20_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 20, 7),
    scene!(95, 9, 5, "world10.std", "enm21.anm", "ecl21_c.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 21, 6),
    scene!(96, 9, 6, "world10.std", "enm20.anm", "ecl20_d.ecl", "bgm/th095_04.wav", PHOTO_FRONT_TITLE_RETROSPECTIVE_KYOTO, 20, 6),
    scene!(97, 9, 7, "world10.std", "enm21.anm", "ecl21_d.ecl", "bgm/th09_08_2.wav", PHOTO_FRONT_TITLE_WIND_GOD_GIRL, 21, 9),
    // group 10
    scene!(100, 10, 0, "world05.std", "enm22.anm", "ecl22_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 22, 6),
    scene!(101, 10, 1, "world05.std", "enm22.anm", "ecl22_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 22, 6),
    scene!(102, 10, 2, "world06.std", "enm23.anm", "ecl23_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 23, 5),
    scene!(103, 10, 3, "world06.std", "enm23.anm", "ecl23_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 23, 6),
    scene!(104, 10, 4, "world09.std", "enm24.anm", "ecl24_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 24, 10),
    scene!(105, 10, 5, "world09.std", "enm24.anm", "ecl24_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 24, 5),
    scene!(106, 10, 6, "world10.std", "enm25.anm", "ecl25_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 25, 3),
    scene!(107, 10, 7, "world10.std", "enm25.anm", "ecl25_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 25, 10),
    // group 11
    scene!(110, 11, 0, "world05.std", "enm22.anm", "ecl22_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 22, 6),
    scene!(111, 11, 1, "world05.std", "enm22.anm", "ecl22_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 22, 6),
    scene!(112, 11, 2, "world06.std", "enm23.anm", "ecl23_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 23, 5),
    scene!(113, 11, 3, "world06.std", "enm23.anm", "ecl23_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 23, 6),
    scene!(114, 11, 4, "world09.std", "enm24.anm", "ecl24_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 24, 10),
    scene!(115, 11, 5, "world09.std", "enm24.anm", "ecl24_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 24, 5),
    scene!(116, 11, 6, "world10.std", "enm25.anm", "ecl25_a.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 25, 3),
    scene!(117, 11, 7, "world10.std", "enm25.anm", "ecl25_b.ecl", "bgm/th095_03.wav", PHOTO_FRONT_TITLE_SLEEPLESS_EASTERN_NIGHT, 25, 10),
];

const GROUP_STARTS: [usize; SCENE_GROUP_COUNT] =
    [0, 6, 12, 20, 29, 37, 45, 53, 61, 69, 77, 85];

pub fn scene_groups() -> [&'static [SceneDef]; SCENE_GROUP_COUNT] {
    std::array::from_fn(|g| {
        let start = GROUP_STARTS[g];
        let len = SCENE_GROUP_COUNTS[g];
        &SCENE_DEFINITIONS[start..start + len]
    })
}

pub fn scene_def(group: usize, scene: usize) -> Option<&'static SceneDef> {
    if group >= SCENE_GROUP_COUNT || scene >= SCENE_GROUP_COUNTS[group] {
        return None;
    }
    Some(&SCENE_DEFINITIONS[GROUP_STARTS[group] + scene])
}

/// One `mission.msg` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionEntry {
    pub group: u16,
    pub scene: u16,
    pub face_asset_index: u8,
    pub score_requirement: i32,
    /// Raw encoded text bytes borrowed from the file (64 bytes per line).
    pub encoded_text: Vec<u8>,
}

pub fn parse_mission_message(data: &[u8]) -> Vec<MissionEntry> {
    let Some(count) = u32_at(data, 0).map(|v| v as i32) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count.max(0) as usize);
    for i in 0..count.max(0) as usize {
        let Some(off) = u32_at(data, 4 + i * 4).map(|v| v as usize) else {
            break;
        };
        if off + 0x0c > data.len() {
            break;
        }
        let e = &data[off..];
        let group = u16::from_le_bytes([e[0], e[1]]);
        let scene = u16::from_le_bytes([e[2], e[3]]);
        let face_asset_index = e[4];
        let score_requirement = i32::from_le_bytes([e[8], e[9], e[10], e[11]]);
        let encoded = e[0x0c..].to_vec();
        out.push(MissionEntry {
            group,
            scene,
            face_asset_index,
            score_requirement,
            encoded_text: encoded,
        });
    }
    out
}

/// `FrontEndController::ResolveSceneText` (0x44C): decodes one 64-byte line.
pub fn resolve_scene_text(encoded: &[u8], column: usize, group: usize, scene: usize) -> String {
    let mut buffer = [0u8; SCENE_TEXT_LINE_BYTES];
    let base = column * SCENE_TEXT_LINE_BYTES;
    let mut key = (scene.wrapping_mul(11) + group.wrapping_mul(7) + 58) as u8;
    for (index, slot) in buffer.iter_mut().enumerate() {
        let source = encoded.get(base + index).copied().unwrap_or(0);
        *slot = source.wrapping_add(key);
        key = key.wrapping_add(((column + 1) * 23 + index) as u8);
    }
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    sjis::decode(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_catalog_is_contiguous_and_matches_counts() {
        let groups = scene_groups();
        assert_eq!(groups.iter().map(|g| g.len()).sum::<usize>(), 93);
        assert_eq!(groups[0][0].stage_data_path, "world01.std");
        assert_eq!(groups[11][7].enemy_ecl_path, "ecl25_b.ecl");
        assert_eq!(scene_def(3, 8).expect("scene").score_entry_index, 38);
        assert!(scene_def(12, 0).is_none());
    }
}
