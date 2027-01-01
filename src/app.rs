//! Window and frame loop on winit (Wayland-only), wgpu (pure Vulkan by default
//! or pure OpenGL/EGL with the `gl` feature) and oxisound-pulse audio.

use std::sync::Arc;
use std::time::Instant;

use crate::audio::audio::Audio;
use crate::core::anm::LoadedId;
use crate::core::background::Background;
use crate::core::effect::PhotoEffectManager;
use crate::core::enemy::{PHOTO_ENEMY_POOL_CAPACITY, PhotoEnemy, PhotoEnemyTimeline};
use crate::core::input::{
    AIM, ControllerButtonMapping, DEMO_INTERRUPT, DOWN, ENTER, InputBinding, KEY_L, KEY_S, LEFT,
    MENU, PAUSE, PHOTO, RIGHT, SKIP, UP, poll_input_frame, script_keys_mask,
};
use crate::core::item::PhotoItemManager;
use crate::core::player::PhotoPlayer;
use crate::core::scene::{
    SCENE_DEFINITIONS, SCENE_EXTRA_GROUP, SCENE_GROUP_COUNT, SCENE_PREVIEW_COLUMN_COUNT,
    SceneDef, parse_mission_message, resolve_scene_text, scene_def, scene_groups,
};
use crate::core::stage::{
    PHOTO_CAPTURE_DISPLAY_PULSE, PHOTO_CAPTURE_DISPLAY_RESTORE, PhotoStage,
};
use crate::core::task::{PhotoTask, ReplayMode};
use crate::core::world::PhotoWorld;
use crate::formats::anm::AnmFile;
use crate::formats::cfg::Config;
use crate::formats::ecl::PhotoEclFile;
use crate::formats::score::{
    ResultSaveData, SCENE_SCORE_RECORD_MAGIC, SCENE_SCORE_RECORD_SIZE, SCENE_SCORE_RECORD_VERSION,
};
use crate::formats::replay::{
    Replay, ReplayFileHeader, ReplayInputData, ReplayInputFrame,
};
use crate::formats::sht::PhotoSht;
use crate::formats::std::StageData;
use crate::core::anm::{F_DRAW_ENABLED, F_FLAG28};
use crate::joystick::Joystick;
use crate::out::drawlist::{Blend, Recorder, Renderer, Rect, TextureData, TexId};
use crate::pacer::{FpsSampler, Pacer, Tick};
#[cfg(feature = "platform")]
use crate::platform::Keyboard;
#[cfg(feature = "platform")]
use crate::render::gfx::Gfx;
use crate::settings::Settings;
use crate::sources::Source;
#[cfg(feature = "platform")]
use winit::application::ApplicationHandler;
#[cfg(feature = "platform")]
use winit::dpi::LogicalSize;
#[cfg(feature = "platform")]
use winit::event::{ElementState, WindowEvent};
#[cfg(feature = "platform")]
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
#[cfg(feature = "platform")]
use winit::keyboard::{KeyCode, PhysicalKey};
#[cfg(feature = "platform")]
use winit::window::{Fullscreen, Window, WindowId};

/// Exact original Japanese window title (CP932 decoded at runtime).
pub const WINDOW_TITLE: &str = "東方文花帖　～ Shoot the Bullet. ver 1.02a";

pub const DEFAULT_WINDOW_WIDTH: f64 = 1024.0;
pub const DEFAULT_WINDOW_HEIGHT: f64 = 768.0;

/// Encodes top-down RGBA8 pixels as a 24-bit bottom-up BGR BMP with the same
/// row padding rules as `MainTakeScreenshot`.
pub fn encode_bmp_24_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = width as usize * 3;
    let stride = (row_bytes + 3) & !3;
    let image_size = stride * height as usize;
    let file_size = 54 + image_size;
    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..height as usize).rev() {
        let mut row = 0usize;
        for x in 0..width as usize {
            let i = (y * width as usize + x) * 4;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            row += 3;
        }
        while row < stride {
            out.push(0);
            row += 1;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Title,
    SceneSelect,
    MusicRoom,
    Replay,
    Options,
    Help,
    Playing,
    Paused,
    Result,
}

// `title.anm` script indices (TitleSharedAnm.hpp, TitleMenuAnm.hpp, OptionsAnm.hpp).
const TITLE_VM_SCRIPT_COUNT: usize = 0x9a;
const TITLE_DRAW_LAYER_FULL: u32 = 7;
const TITLE_SCRIPT_LOGO: i32 = 0x19;
const TITLE_SCRIPT_SUBTITLE: i32 = 0x1a;
const TITLE_SCRIPT_COPYRIGHT: i32 = 0x1b;
const TITLE_SCRIPT_GRAIN_TOP: i32 = 0x64;
const TITLE_SCRIPT_GRAIN_BOTTOM: i32 = 0x65;
const TITLE_SCRIPT_MAIN_BG_LEFT: i32 = 0x66;
const TITLE_SCRIPT_MAIN_BG_RIGHT: i32 = 0x67;
const TITLE_SCRIPT_SUBMENU_BG_LEFT: i32 = 0x68;
const TITLE_SCRIPT_SUBMENU_BG_RIGHT: i32 = 0x69;
const REPLAY_BROWSER_SCRIPT_HEADING: i32 = 0x1f;
const REPLAY_BROWSER_SCRIPT_NAVIGATION_HINT: i32 = 0x47;
const REPLAY_BROWSER_PAGE_COUNT: usize = 4;
const REPLAY_BROWSER_ROWS_PER_PAGE: usize = 20;
const REPLAY_NUMBERED_SLOT_COUNT: usize = 20;
const REPLAY_BROWSER_SLOT_COUNT: usize = REPLAY_BROWSER_PAGE_COUNT * REPLAY_BROWSER_ROWS_PER_PAGE;
const REPLAY_BROWSER_OPEN_FRAMES: u32 = 30;
const REPLAY_BROWSER_ANM_DISMISS: i16 = 1;
const SOUND_INVALID: i32 = 0x25;
const PAUSE_SCRIPT_PAUSE_CAPTURE: i32 = 0;
const PAUSE_SCRIPT_FAILED_CAPTURE: i32 = 1;
const PAUSE_SCRIPT_SUCCESS_CAPTURE: i32 = 2;
const PAUSE_SCRIPT_PAUSE_TITLE: i32 = 3;
const PAUSE_SCRIPT_PAUSE_RESUME: i32 = 4;
const PAUSE_SCRIPT_PAUSE_RETRY: i32 = 5;
const PAUSE_SCRIPT_PAUSE_QUIT: i32 = 6;
const PAUSE_SCRIPT_FAILED_TITLE: i32 = 7;
const PAUSE_SCRIPT_FAILED_RETRY: i32 = 8;
const PAUSE_SCRIPT_FAILED_QUIT: i32 = 9;
const PAUSE_SCRIPT_FAILED_SAVE_REPLAY: i32 = 10;
const PAUSE_SCRIPT_SUCCESS_TITLE: i32 = 11;
const PAUSE_SCRIPT_SUCCESS_RETRY: i32 = 12;
const PAUSE_SCRIPT_SUCCESS_NEXT_SCENE: i32 = 13;
const PAUSE_SCRIPT_SUCCESS_RETURN: i32 = 14;
const PAUSE_SCRIPT_SUCCESS_SAVE_REPLAY: i32 = 15;
const PAUSE_SCRIPT_PLAYBACK_RESULT_REPLAY: i32 = 19;
const PAUSE_SCRIPT_PLAYBACK_RESULT_END: i32 = 20;
const RESULT_VM_COUNT: usize = 21;
const RESULT_VM_PAUSE_CAPTURE: usize = 0;
const RESULT_VM_FAILED_CAPTURE: usize = 1;
const RESULT_VM_SUCCESS_CAPTURE: usize = 2;
const RESULT_VM_PAUSE_TITLE: usize = 3;
const RESULT_VM_PAUSE_RESUME: usize = 4;
const RESULT_VM_PAUSE_RETRY: usize = 5;
const RESULT_VM_PAUSE_QUIT: usize = 6;
const RESULT_VM_FAILED_TITLE: usize = 7;
const RESULT_VM_FAILED_RETRY: usize = 8;
const RESULT_VM_FAILED_QUIT: usize = 9;
const RESULT_VM_FAILED_SAVE_REPLAY: usize = 10;
const RESULT_VM_SUCCESS_TITLE: usize = 11;
const RESULT_VM_SUCCESS_RETRY: usize = 12;
const RESULT_VM_SUCCESS_NEXT_SCENE: usize = 13;
const RESULT_VM_SUCCESS_RETURN: usize = 14;
const RESULT_VM_SUCCESS_SAVE_REPLAY: usize = 15;
const RESULT_VM_PLAYBACK_RESULT_REPLAY: usize = 19;
const RESULT_VM_PLAYBACK_RESULT_END: usize = 20;
const PAUSE_INTERRUPT_FADE_OUT: i16 = 1;
const PAUSE_INTERRUPT_SELECT: i16 = 2;
const PAUSE_INTERRUPT_DESELECT: i16 = 3;
const RESULT_MENU_INPUT_DELAY_FRAMES: u32 = 10;
const RESULT_MENU_EXIT_FRAMES: u32 = 8;
const RESULT_EXIT_NONE: u8 = 0;
const RESULT_EXIT_PAUSE_RESUME: u8 = 1;
const RESULT_EXIT_RETRY: u8 = 2;
const RESULT_EXIT_TITLE: u8 = 3;
const RESULT_EXIT_SCENE_SELECT: u8 = 4;
const RESULT_EXIT_NEXT_SCENE: u8 = 5;
const RESULT_EXIT_REPLAY_RESTART: u8 = 6;
const RESULT_EXIT_REPLAY_EXIT: u8 = 7;
const RESULT_EXIT_SAVE_REPLAY: u8 = 8;
const RESULT_DISABLED_ITEM_COLOR: u32 = 0x8000_0000;
const RESULT_STATS_FADE_FRAMES: u32 = 30;
const RESULT_STATS_FADE_DIVISOR: u32 = 32;
const RESULT_STATS_X: f32 = 230.0;
const RESULT_SCORE_Y: f32 = 40.0;
const RESULT_HIGH_SCORE_Y: f32 = 54.0;
const RESULT_TOTAL_SCORE_Y: f32 = 68.0;
const RESULT_SLOW_RATE_Y: f32 = 82.0;
const RESULT_SHOT_SCORE_Y: f32 = 290.0;
const RESULT_MESSAGE_X: f32 = 212.0;
const RESULT_MESSAGE_Y: f32 = 224.0;
const RESULT_SLOW_RATE_COLOR: u32 = 0xffd0_d0e0;
const RESULT_NOTICE_COLOR: u32 = 0xffff_ff00;
const RESULT_NON_RECORD_PHOTO_MENU_KIND: u8 = 5;
const PHOTO_ANM_CAPTURE_DISPLAY_STRIDE: i32 = 2;
const PHOTO_ANM_CAPTURE_RESULT_OFFSET: i32 = 1;
const PHOTO_RESULT_PREVIEW_DISMISS: i16 = 1;
const PHOTO_RESULT_PREVIEW_EXIT_LEFT: i16 = 7;
const PHOTO_RESULT_PREVIEW_ENTER_FROM_LEFT: i16 = 9;
const PHOTO_RESULT_TEXTURE_SIZE: f32 = 256.0;
const RESULT_KEYBOARD_COLUMNS: usize = 16;
const RESULT_KEYBOARD_ROWS: usize = 6;
const RESULT_KEY_COUNT: usize = RESULT_KEYBOARD_COLUMNS * RESULT_KEYBOARD_ROWS;
const RESULT_KEY_SPACE: usize = RESULT_KEY_COUNT - 3;
const RESULT_KEY_BACKSPACE: usize = RESULT_KEY_COUNT - 2;
const RESULT_KEY_END: usize = RESULT_KEY_COUNT - 1;
const RESULT_NAME_LENGTH: usize = 8;
const RESULT_LIST_X: f32 = 144.0;
const RESULT_LIST_Y: f32 = 64.0;
const RESULT_LIST_LINE_HEIGHT: f32 = 18.0;
const RESULT_TITLE_X: f32 = 160.0;
const RESULT_TITLE_Y: f32 = 32.0;
const RESULT_NAME_ROW_Y: f32 = 128.0;
const RESULT_NAME_CURSOR_X: f32 = 198.0;
const RESULT_NAME_CHAR_WIDTH: f32 = 9.0;
const RESULT_KEYBOARD_X: f32 = 208.0;
const RESULT_KEYBOARD_Y: f32 = 320.0;
const RESULT_KEY_SPACING_X: f32 = 12.0;
const RESULT_KEY_SPACING_Y: f32 = 16.0;
const RESULT_KEY_PULSE_MIN_SCALE: f32 = 1.2;
const RESULT_KEY_PULSE_MAX_SCALE: f32 = 2.0;
const RESULT_KEY_PULSE_RANGE: f32 = 0.8;
const RESULT_KEY_PULSE_HALF_FRAMES: u32 = 16;
const RESULT_KEY_CENTRING: f32 = 8.0;
const RESULT_UNSELECTED_SLOT_COLOR: u32 = 0xff40_4040;
const RESULT_NAME_CURSOR_COLOR: u32 = 0xa0ff_ffc0;
const RESULT_SELECTED_KEY_COLOR: u32 = 0xffff_ffc0;
const RESULT_KEY_COLOR: u32 = 0xc0c0_c0c0;
const RESULT_ALPHABET: &[u8; 96] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;_@abcdefghijklmnopqrstuvwxyz+-/*=%0123456789#!?'\"$(){}[]<>&\\|~^ --";
const HELP_SCRIPT_HEADING: i32 = 0x18;
const HELP_SCRIPT_PAGE: i32 = 0x90;
const HELP_SCRIPT_TOPIC_FIRST: i32 = 0x91;
const HELP_PAGE_COUNT: usize = 9;
const HELP_MENU_INPUT_DELAY_FRAMES: u32 = 20;
const HELP_ANM_DISMISS: i16 = 1;
const HELP_ANM_SELECT_TOPIC: i16 = 2;
const HELP_ANM_DESELECT_TOPIC: i16 = 3;
const TITLE_ANM_TEXTURE_MENU_CONTENT: usize = 13;
const OPTIONS_SCRIPT_HEADING: i32 = 0x6a;
const OPTIONS_SCRIPT_FIRST_ROW: i32 = 0x6b;
const OPTIONS_SCRIPT_LAST_ROW: i32 = 0x81;
const OPTIONS_ROW_COUNT: usize = 7;
const OPTIONS_OPEN_FRAMES: u32 = 30;
const TITLE_MENU_OPEN_FRAMES: u32 = 30;
const TITLE_MENU_CHOICE_COUNT: usize = 6;

const TITLE_ANM_BACKGROUND_FADE_OUT: i16 = 1;
const TITLE_ANM_LOGO_RESTORE_MAIN_MENU: i16 = 2;
const TITLE_ANM_LOGO_ENTER_SUBMENU: i16 = 3;
const TITLE_MENU_ROW_DISMISS: i16 = 1;
const TITLE_MENU_ROW_SELECT: i16 = 2;
const TITLE_MENU_ROW_DESELECT: i16 = 3;
const TITLE_VERSION_ANM_RESTORE_MAIN_MENU: i16 = 2;
const TITLE_VERSION_ANM_DIM_IN_SUBMENU: i16 = 3;
const OPTIONS_ANM_DISMISS: i16 = 1;
const OPTIONS_ANM_SELECT_ROW: i16 = 2;
const OPTIONS_ANM_DESELECT_ROW: i16 = 3;
const OPTIONS_ANM_MODE_ACTIVE: i16 = 4;
const OPTIONS_ANM_MODE_INACTIVE: i16 = 5;
const OPTIONS_VOLUME_STEP: i32 = 5;
const OPTIONS_SFX_PREVIEW_FRAMES: u32 = 40;
const OPTIONS_JOYSTICK_BUTTON_COUNT: i16 = 32;
const OPTIONS_ANM_SPRITE_ZERO: i32 = 0x66;

// UI sound cue indices (`SoundIdx` in SoundPlayer.hpp).
const SOUND_SELECT: i32 = 0x0a;
const SOUND_BACK: i32 = 0x0b;
const SOUND_MOVE_MENU: i32 = 0x0c;
const SOUND_TAKE_PHOTO: i32 = 0x29;

struct ReplayRecording {
    frames: Vec<ReplayInputFrame>,
    fps_samples: Vec<u8>,
    rng_seed: u16,
}

#[derive(Clone)]
struct ReplaySlot {
    name: String,
    file: std::path::PathBuf,
    input: ReplayInputData,
}

#[derive(Clone, Default)]
struct MusicRoomEntry {
    path: String,
    title: String,
    descriptions: [String; 8],
}

#[derive(Clone, Default)]
struct MissionScene {
    score_requirement: i32,
    face_asset_index: i8,
    encoded_text: Vec<u8>,
}

struct MissionData {
    scenes: Vec<Option<MissionScene>>,
    special: [Option<MissionScene>; 4],
}

impl MissionData {
    fn load(source: &Source) -> Self {
        let mut data = Self {
            scenes: vec![None; 120],
            special: [None, None, None, None],
        };
        let Some(raw) = source.read("sprt/mission.msg") else {
            return data;
        };
        for entry in parse_mission_message(&raw) {
            let group = entry.group as usize;
            let scene = entry.scene as usize;
            let mut encoded = entry.encoded_text;
            encoded.truncate(0x40 * SCENE_PREVIEW_COLUMN_COUNT);
            let meta = MissionScene {
                score_requirement: entry.score_requirement,
                face_asset_index: entry.face_asset_index as i8,
                encoded_text: encoded,
            };
            if group < SCENE_GROUP_COUNT {
                if let Some(def) = scene_def(group, scene) {
                    data.scenes[def.score_entry_index] = Some(meta);
                }
            } else if group == 98 && scene < data.special.len() {
                data.special[scene] = Some(meta);
            }
        }
        data
    }

    fn scene(&self, group: usize, scene: usize) -> Option<&MissionScene> {
        let def = scene_def(group, scene)?;
        self.scenes.get(def.score_entry_index)?.as_ref()
    }

    fn score_requirement(&self, group: usize, scene: usize) -> i32 {
        self.scene(group, scene)
            .map_or(0, |m| m.score_requirement)
    }

    fn face_asset_index(&self, group: usize, scene: usize) -> i8 {
        self.scene(group, scene).map_or(0, |m| m.face_asset_index)
    }

    fn encoded_text(&self, group: usize, scene: usize) -> &[u8] {
        self.scene(group, scene)
            .map_or(&[], |m| m.encoded_text.as_slice())
    }

    fn special_encoded_text(&self, slot: usize) -> &[u8] {
        self.special
            .get(slot)
            .and_then(|entry| entry.as_ref())
            .map_or(&[], |m| m.encoded_text.as_slice())
    }

    fn special_face_asset_index(&self, slot: usize) -> i8 {
        self.special
            .get(slot)
            .and_then(|entry| entry.as_ref())
            .map_or(0, |m| m.face_asset_index)
    }
}

const TITLE_ATTRACT_IDLE_FRAMES: u32 = 1800;
const TITLE_ATTRACT_DEMO_COUNT: usize = 3;
const SCENE_SELECT_FIRST_PAGE_GROUPS: usize = 3;
const SCENE_SELECT_SECOND_PAGE_GROUPS: usize = 6;
const SCENE_SELECT_OPEN_FRAMES: u32 = 30;
const SCENE_SELECT_GROUP_SWITCH_FRAME: u32 = 20;
const SCENE_GROUP_TINT_FRAMES: i32 = 60;
const SCENE_GROUP_COLORS: [u32; SCENE_GROUP_COUNT] = [
    0xffff_c0c0,
    0xffc0_d0ff,
    0xffbf_ffff,
    0xffff_ffc0,
    0xffff_c0c0,
    0xffc0_ffd0,
    0xffff_b0b0,
    0xffe0_c0ff,
    0xffff_c0e0,
    0xffff_b0ff,
    0xff80_8080,
    0xff80_80ff,
];
const SCENE_LOCKED_INITIAL_COLOR: u32 = 0xffff_ffff;
const SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE: i32 = 18;
const SCENE_SELECT_SCRIPT_BEST_SHOT_SHADE: i32 = 19;
const SCENE_SELECT_SCRIPT_MISSION_CARD: i32 = 20;
const SCENE_SELECT_SCRIPT_PORTRAIT: i32 = 21;
const SCENE_SELECT_SCRIPT_PORTRAIT_LOWER: i32 = 22;
const SCENE_SELECT_SCRIPT_HEADING: i32 = 30;
const SCENE_SELECT_SCRIPT_LEVEL_LABEL: i32 = 32;
const SCENE_SELECT_SCRIPT_SPECIAL_EDITION_LABEL: i32 = 33;
const SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER: i32 = 34;
const SCENE_SELECT_SCRIPT_PREVIOUS_LEVEL_ARROW: i32 = 35;
const SCENE_SELECT_SCRIPT_NEXT_LEVEL_ARROW: i32 = 36;
const SCENE_ROW_CAPTION_FIRST: i32 = 37;
const SCENE_ROW_SCRIPT_STRIDE: i32 = 3;
const SCENE_ROW_COUNT: usize = 9;
const SCENE_ROW_DISMISS: i16 = 1;
const SCENE_ROW_HIGHLIGHT: i16 = 2;
const SCENE_ROW_DIM: i16 = 3;
const SCENE_ROW_SLIDE_OUT_LEFT: i16 = 7;
const SCENE_ROW_SLIDE_OUT_RIGHT: i16 = 8;
const SCENE_ROW_SLIDE_IN_FROM_LEFT: i16 = 9;
const SCENE_ROW_SLIDE_IN_FROM_RIGHT: i16 = 10;
const SCENE_SELECT_SCRIPT_BEST_SHOT_CAPTION: i32 = 68;
const SCENE_SELECT_SCRIPT_DETAILS_BACKDROP: i32 = 69;
const SCENE_SELECT_SCRIPT_CONTROLS_HINT: i32 = 70;
const SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT: i32 = 130;
const SCENE_SELECT_SCRIPT_HEADING_DISMISS: i16 = 1;
const SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT_DISMISS: i16 = 1;
const SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE_DISMISS: i16 = 1;
const SCENE_SELECT_BEST_SHOT_REVEAL_PREVIEW: i16 = 2;
const SCENE_SELECT_BEST_SHOT_RESET_TINT: i16 = 5;
const SCENE_SELECT_BEST_SHOT_SLIDE_OUT_LEFT: i16 = 7;
const SCENE_SELECT_BEST_SHOT_SLIDE_OUT_RIGHT: i16 = 8;
const SCENE_SELECT_BEST_SHOT_SLIDE_IN_FROM_LEFT: i16 = 9;
const SCENE_SELECT_BEST_SHOT_SLIDE_IN_FROM_RIGHT: i16 = 10;
const SCENE_SELECT_DETAIL_DISMISS: i16 = 1;
const SCENE_SELECT_REVEAL_ASSET: i16 = 4;
const SCENE_SELECT_HIDE_STALE_ASSET: i16 = 5;
const SCENE_DETAIL_SCRIPT_SCORE_CAPTION: i32 = 72;
const SCENE_DETAIL_SCRIPT_LEVEL_NUMBER: i32 = 73;
const SCENE_DETAIL_SCRIPT_LEVEL_SCENE_DASH: i32 = 74;
const SCENE_DETAIL_SCRIPT_SCENE_NUMBER: i32 = 75;
const SCENE_DETAIL_SCRIPT_MONTH_TENS: i32 = 76;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_CAPTION: i32 = 92;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_UNIT: i32 = 93;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_100000: i32 = 94;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_10000: i32 = 95;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_1000: i32 = 96;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_100: i32 = 97;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_10: i32 = 98;
const SCENE_DETAIL_SCRIPT_ATTEMPTS_1: i32 = 99;
const SCENE_DETAIL_CAPTURE_STRIP_COUNT: usize = 16;
const SCENE_DETAIL_SPRITE_ORANGE_ZERO: i32 = 39;
const SCENE_DETAIL_SPRITE_ORANGE_ONE: i32 = 40;
const SCENE_DETAIL_SPRITE_ORANGE_DASH: i32 = 52;
const SCENE_DETAIL_SPRITE_GREEN_ZERO: i32 = 75;
const SCENE_SELECT_SPRITE_LARGE_LEVEL_ONE: i32 = 55;
const SCENE_DETAIL_INTERRUPT_REVEAL_SELECTION_NUMBER: i16 = 2;
const SCENE_TEXT_MESSAGE_GROUP: usize = 98;
const SCENE_PREVIEW_NOTE_COLOR: u32 = 0x00df_8f8f;
const SCENE_PREVIEW_TITLE_COLOR: u32 = 0x00cf_cfff;
const SCENE_COMMENT_TEXT_COLOR: u32 = 0x00ef_cfcf;
const SCENE_PREVIEW_GLYPH_SIZE: u8 = 19;
const SCENE_PREVIEW_FIRST_LINE_FRAME: u32 = 8;
const SCENE_PREVIEW_LINE_INTERVAL: u32 = 4;
const SCENE_SELECT_TEXT_SCRIPT_PREVIEW_TOP: i32 = 11;
const SCENE_SELECT_TEXT_SCRIPT_PREVIEW_MIDDLE: i32 = 12;
const SCENE_SELECT_TEXT_SCRIPT_PREVIEW_BOTTOM: i32 = 13;

#[cfg(feature = "platform")]
struct Running {
    gfx: Gfx,
    source: Source,
    settings: Settings,
    cfg: Config,
    config_from_file: bool,
    world: PhotoWorld,
    audio: Audio,
    recorder: Recorder,
    input: InputBinding,
    keyboard: Keyboard,
    joystick: Joystick,
    input_script: Option<(Vec<u16>, usize)>,
    script_keys: Vec<(u32, u32, u16)>,
    pacer: Pacer,
    fps_sampler: FpsSampler,
    frame: u64,
    quit: bool,
    save_dir: Option<std::path::PathBuf>,
    front_loaded: Option<LoadedId>,
    bullet_loaded: Option<LoadedId>,
    player_loaded: Option<LoadedId>,
    photo_loaded: Option<LoadedId>,
    title_loaded: Option<LoadedId>,
    title_v_loaded: Option<LoadedId>,
    pause_loaded: Option<LoadedId>,
    title_vms: [u32; TITLE_VM_SCRIPT_COUNT],
    title_version_vm: u32,
    saved_game_speed: f32,
    screen: Screen,
    screen_timer: u32,
    ui_timer: u32,
    saved_title_selection: usize,
    options_saved_windowed: u8,
    options_binding: ControllerButtonMapping,
    options_last_pad_button: i16,
    pad: crate::core::input::PadState,
    pending_apply_windowed: Option<u8>,
    menu_selection: usize,
    menu_group: usize,
    menu_scene: usize,
    result_cleared: bool,
    replay_slots: Vec<Option<ReplaySlot>>,
    replay_page: usize,
    replay_row: usize,
    replay_saved_selection: usize,
    mission: MissionData,
    scene_group_cursor: usize,
    scene_group_count: usize,
    scene_cursors: [usize; SCENE_GROUP_COUNT],
    selected_score_entry_index: usize,
    scene_last_queued_face: i32,
    scene_preview_timer: u32,
    scene_preview_text_vms: [u32; 3],
    scene_show_rates: bool,
    scene_details_visible: bool,
    result_vms: [u32; RESULT_VM_COUNT],
    result_kind: u8,
    result_menu_first: usize,
    result_menu_count: usize,
    result_next_disabled: bool,
    result_replay_restart: Option<Replay>,
    result_replay_source: Option<Replay>,
    result_return_kind: u8,
    result_return_selection: usize,
    result_flow: u8,
    result_exit_action: u8,
    result_replay_name: [u8; 9],
    result_name_cursor: usize,
    result_keyboard_selection: usize,
    result_flow_timer: u32,
    result_photo_vm: u32,
    result_photo_transition_vm: u32,
    result_photo_cursor: i32,
    result_photo_count: i32,
    result_notification_timer: i32,
    replay_attract: bool,
    title_idle_frames: u32,
    title_next_demo: usize,
    music_entries: Vec<MusicRoomEntry>,
    music_description_vms: [u32; 8],
    music_state: u8,
    music_timer: u32,
    help_state: u8,
    help_timer: u32,
    help_page_vm: u32,
    replay_recording: Option<ReplayRecording>,
    replay_playback: Option<Replay>,
    replay_frame: usize,
}

#[cfg(feature = "platform")]
impl Running {
    fn new(gfx: Gfx, source: Source, settings: Settings) -> anyhow::Result<Self> {
        let save_dir = settings.save_dir.clone().or_else(|| Some(source.dir.clone()));
        let cfg_data = save_dir
            .as_deref()
            .and_then(|d| std::fs::read(crate::sources::find_file(d, "th095.cfg")).ok());
        let parsed_cfg = cfg_data
            .as_deref()
            .and_then(Config::from_bytes_checked);
        let config_from_file = parsed_cfg.is_some();
        let cfg = parsed_cfg.unwrap_or_default();
        let seed = settings.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u16)
        });
        let mut rng = crate::core::rng::Rng::seeded(seed);
        let alternate_rng = crate::core::rng::Rng::seeded(seed);
        let score_bytes = save_dir
            .as_deref()
            .and_then(|d| std::fs::read(crate::sources::find_file(d, "scoreth095.dat")).ok());
        let mut world = PhotoWorld::new();
        world.anm.rng = rng;
        world.anm.alternate_rng = alternate_rng;
        world.save_data = ResultSaveData::parse_score_file(score_bytes.as_deref(), &mut rng);

        let mut recorder = Recorder::new();
        let resolver_source = source.clone();
        let mut load_slot = |slot: usize, name: &str| -> anyhow::Result<Option<LoadedId>> {
            let Some(raw) = source.read(name) else {
                return Ok(None);
            };
            let id = world
                .anm
                .load_anm(&mut recorder, slot, name, raw, |ext| {
                    resolver_source.read_disk(ext).or_else(|| resolver_source.read(ext))
                })
                .map_err(anyhow::Error::msg)?;
            let _ = &mut rng;
            Ok(Some(id))
        };
        let text_loaded = load_slot(0, "text.anm")?;
        let ascii_loaded = load_slot(1, "ascii.anm")?;
        let capture_loaded = load_slot(3, "capture.anm")?;
        let front_loaded = load_slot(5, "front.anm")?;
        let bullet_loaded = load_slot(6, "bullet.anm")?;
        let player_loaded = load_slot(7, "player.anm")?;
        let photo_loaded = load_slot(9, "photo.anm")?;
        let title_loaded = load_slot(11, "title.anm")?;
        let title_v_loaded = load_slot(12, "title_v.anm")?;
        let pause_loaded = load_slot(10, "pause.anm")?;
        world.text_anm = text_loaded;
        world.ascii_anm = ascii_loaded;
        world.capture_anm = capture_loaded;
        world.ascii = crate::core::ascii::AsciiManager::new(ascii_loaded);

        let mut audio = Audio::new(source.clone(), settings.no_audio);
        audio.ensure_started();
        audio.set_bgm_volume(i32::from(cfg.music_volume));
        audio.set_sfx_volume(i32::from(cfg.sfx_volume));
        audio.set_preload_bgm_mode(cfg.options.preload_music());
        audio.set_bgm_pause_enabled(cfg.unknown_0b7[0] == 1);

        let input_script = settings
            .input
            .as_deref()
            .and_then(crate::core::input::parse_script)
            .map(|v| (v, 0usize));
        let script_keys = match settings.script_keys.as_deref() {
            Some(spec) => crate::core::input::parse_key_ranges(spec).unwrap_or_default(),
            None => Vec::new(),
        };
        let mut pacer = Pacer::new(settings.turbo);
        pacer.set_fast_frames(settings.fast_frames || settings.exit_after_frames.is_some());
        if settings.fast_boot || settings.headless {
            pacer.set_fast_frames(true);
        }

        let initial_scene = select_scene(&settings);
        let direct_start = settings.scene_group.is_some()
            || settings.scene.is_some()
            || settings.script_keys.is_some();
        let start_group = settings.scene_group.unwrap_or(0).min(SCENE_GROUP_COUNT - 1);
        let start_scene = settings.scene.unwrap_or(0);
        let screen = if direct_start {
            Screen::Playing
        } else {
            Screen::Title
        };
        let music_entries = load_music_entries(&source);
        let mission = MissionData::load(&source);
        let mut input = InputBinding::default();
        input.joystick_mapping = cfg.bindings[0];
        let mut running = Self {
            gfx,
            source,
            settings,
            cfg,
            config_from_file,
            world,
            audio,
            recorder,
            input,
            keyboard: Keyboard::new(),
            joystick: Joystick::new(),
            input_script,
            script_keys,
            pacer,
            fps_sampler: FpsSampler::new(),
            frame: 0,
            quit: false,
            save_dir,
            front_loaded,
            bullet_loaded,
            player_loaded,
            photo_loaded,
            title_loaded,
            title_v_loaded,
            pause_loaded,
            title_vms: [0; TITLE_VM_SCRIPT_COUNT],
            title_version_vm: 0,
            saved_game_speed: 1.0,
            screen,
            screen_timer: 0,
            ui_timer: 0,
            saved_title_selection: 0,
            options_saved_windowed: cfg.windowed,
            options_binding: cfg.bindings[0],
            options_last_pad_button: OPTIONS_JOYSTICK_BUTTON_COUNT,
            pad: crate::core::input::PadState::default(),
            pending_apply_windowed: None,
            menu_selection: 0,
            menu_group: start_group,
            menu_scene: start_scene,
            result_cleared: false,
            replay_slots: vec![None; REPLAY_BROWSER_SLOT_COUNT],
            replay_page: 0,
            replay_row: 0,
            replay_saved_selection: 0,
            mission,
            scene_group_cursor: 0,
            scene_group_count: SCENE_SELECT_FIRST_PAGE_GROUPS,
            scene_cursors: [0; SCENE_GROUP_COUNT],
            selected_score_entry_index: 0,
            scene_last_queued_face: -1,
            scene_preview_timer: 0,
            scene_preview_text_vms: [0; 3],
            scene_show_rates: false,
            scene_details_visible: true,
            result_vms: [0; RESULT_VM_COUNT],
            result_kind: 0,
            result_menu_first: 0,
            result_menu_count: 0,
            result_next_disabled: false,
            result_replay_restart: None,
            result_replay_source: None,
            result_return_kind: 0,
            result_return_selection: 0,
            result_flow: 0,
            result_exit_action: RESULT_EXIT_NONE,
            result_replay_name: [b' '; 9],
            result_name_cursor: 0,
            result_keyboard_selection: 0,
            result_flow_timer: 0,
            result_photo_vm: 0,
            result_photo_transition_vm: 0,
            result_photo_cursor: 0,
            result_photo_count: 0,
            result_notification_timer: 0,
            replay_attract: false,
            title_idle_frames: 0,
            title_next_demo: 0,
            music_entries,
            music_description_vms: [0; 8],
            music_state: 0,
            music_timer: 0,
            help_state: 0,
            help_timer: 0,
            help_page_vm: 0,
            replay_recording: None,
            replay_playback: None,
            replay_frame: 0,
        };
        if screen == Screen::Playing {
            running.load_scene(initial_scene)?;
            running.begin_recording();
        } else {
            running.setup_title_anm();
            running.play_title_music();
        }
        Ok(running)
    }

    fn load_scene(&mut self, scene_index: usize) -> anyhow::Result<()> {
        let scene: SceneDef = *SCENE_DEFINITIONS
            .get(scene_index)
            .ok_or_else(|| anyhow::anyhow!("scene index {scene_index} out of range"))?;
        let source = self.source.clone();
        let bullet_loaded = self
            .bullet_loaded
            .ok_or_else(|| anyhow::anyhow!("bullet.anm missing"))?;
        let player_loaded = self
            .player_loaded
            .ok_or_else(|| anyhow::anyhow!("player.anm missing"))?;
        let photo_loaded = self
            .photo_loaded
            .ok_or_else(|| anyhow::anyhow!("photo.anm missing"))?;
        let front_loaded = self
            .front_loaded
            .ok_or_else(|| anyhow::anyhow!("front.anm missing"))?;
        let ascii_loaded = self.world.ascii_anm;

        crate::core::timer::set_anm_game_speed(1.0);
        // Clear previous scene VMs while keeping loaded resources/textures.
        self.world.anm.clear_all_vms();
        self.world.last_frame_rgba = None;
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        // Stage background.
        self.world.anm.release_anm(4);
        let stage_raw = source
            .read(scene.stage_data_path)
            .ok_or_else(|| anyhow::anyhow!("missing stage {}", scene.stage_data_path))?;
        let stage_data = StageData::parse(stage_raw)?;
        self.world.background = Background::new(Some(photo_loaded));
        self.world.background.photo_anm = Some(photo_loaded);
        self.world.background.load_stage(
            &stage_data,
            &mut self.world.anm,
            &mut self.recorder,
            &mut |name| {
                source
                    .read_disk(name)
                    .or_else(|| source.read(name))
            },
        ).map_err(anyhow::Error::msg)?;
        self.world.stage = PhotoStage::new();
        self.world.stage.initialize(photo_loaded);

        // Enemy ANM + ECL.
        self.world.anm.release_anm(8);
        let enemy_base = scene
            .enemy_anm_path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(scene.enemy_anm_path)
            .to_owned();
        let enemy_raw = source
            .read(scene.enemy_anm_path)
            .ok_or_else(|| anyhow::anyhow!("missing enemy ANM {}", scene.enemy_anm_path))?;
        let enemy_anm = self.world.anm.load_anm(
            &mut self.recorder,
            8,
            &enemy_base,
            enemy_raw,
            |ext| source.read_disk(ext).or_else(|| source.read(ext)),
        ).map_err(anyhow::Error::msg)?;
        let ecl_raw = source
            .read(scene.enemy_ecl_path)
            .ok_or_else(|| anyhow::anyhow!("missing ECL {}", scene.enemy_ecl_path))?;
        let ecl = PhotoEclFile::parse(ecl_raw)?;

        self.world.enemies = crate::core::enemy::PhotoEnemyManager::new();
        self.world.enemies.enemy_anm = Some(enemy_anm);
        self.world.enemies.ecl_file = Some(ecl);
        for (i, timeline) in self.world.enemies.timelines.iter_mut().enumerate() {
            *timeline = PhotoEnemyTimeline::default();
            let _ = i;
        }
        for enemy in &mut self.world.enemies.enemy_pool {
            *enemy = PhotoEnemy::default();
            enemy.control.active = false;
        }
        let _ = PHOTO_ENEMY_POOL_CAPACITY;

        self.world.bullets = crate::core::bullet::PhotoBulletManager::new();
        self.world.bullets.initialize(bullet_loaded);
        self.world.effects = PhotoEffectManager::new();
        self.world.effects.initialize(bullet_loaded);
        self.world.items = PhotoItemManager::new();
        self.world.items.initialize(bullet_loaded);

        // Player and shot data.
        let sht_raw = source
            .read("player.sht")
            .ok_or_else(|| anyhow::anyhow!("missing player.sht"))?;
        let sht = PhotoSht::parse(&sht_raw)?;
        self.world.player = PhotoPlayer::new();
        self.world
            .player
            .initialize(&mut self.world.anm, player_loaded, photo_loaded, bullet_loaded, sht)
            .map_err(anyhow::Error::msg)?;

        // Front HUD.
        self.world.front = crate::core::front::PhotoFrontManager::new();
        self.world
            .front
            .initialize(&mut self.world.anm, front_loaded, scene.front_script_index, false, false);
        self.world.stage.front_anm = Some(front_loaded);

        self.world.task = PhotoTask::new();
        self.world.task.best_shot_index = scene.score_entry_index as i32;
        self.world.task.replay_mode = ReplayMode::Record;
        self.world.task.gameplay_load_active = false;
        self.world.task.reset_fps_sample = true;
        self.fps_sampler.reset_lag();
        self.world.scene_index = scene_index;
        self.world.group_index = scene.group;
        self.world.best_shot_index = scene.score_entry_index;
        self.world.music_path = scene.music_path.to_owned();
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        self.world.clear_color = 0;
        self.world.frame_counter = 0;
        self.world.timestamp = 0;
        self.world.slow_rate = self.fps_sampler.slow_rate();
        // PhotoGameTask::InitializeSubsystems clears the cached record when
        // the scene's best-shot file is absent.
        if let Some(dir) = self.save_dir.clone() {
            let best_path = if scene.group != crate::core::scene::SCENE_EXTRA_GROUP {
                format!("bestshot/bs_{:02}_{}.dat", scene.group + 1, scene.scene + 1)
            } else {
                format!("bestshot/bs_ex_{}.dat", scene.scene + 1)
            };
            if !crate::sources::find_file(&dir, &best_path).exists()
                && let Some(entry) = self
                    .world
                    .save_data
                    .score_entries
                    .get_mut(scene.score_entry_index as usize)
            {
                entry.capture_time = 0;
                entry.score_breakdown.final_score = 0;
            }
        }
        let _ = ascii_loaded;
        if !self.audio.track_names().is_empty() {
            self.audio.play_bgm_name(&self.world.music_path);
        }
        log::info!(
            "scene loaded: {}-{} ({}) {} + {}",
            scene.group + 1,
            scene.scene + 1,
            scene.stage_data_path,
            scene.enemy_anm_path,
            scene.enemy_ecl_path
        );
        Ok(())
    }

    fn poll_input(&mut self) {
        let (mut pad, _) = self.joystick.poll();
        pad.x_threshold = i32::from(self.cfg.pad_x_axis);
        pad.y_threshold = i32::from(self.cfg.pad_y_axis);
        self.pad = pad;
        let mut word = self.keyboard.word();
        if let Some((script, index)) = &mut self.input_script {
            word = script.get(*index).copied().unwrap_or(0);
            *index += 1;
        }
        if !self.script_keys.is_empty() {
            word = script_keys_mask(&self.script_keys, self.frame);
        }
        poll_input_frame(&mut self.input, word, &self.pad);
    }

    fn add_hud(&mut self) {
        let scene = SCENE_DEFINITIONS
            .get(self.world.scene_index)
            .copied()
            .unwrap_or(SCENE_DEFINITIONS[0]);
        self.world.ascii.reset_strings();
        if self.world.task.gameplay_load_active || self.world.stage.first_capture_frame {
            return;
        }
        let task = &self.world.task;
        let save = &self.world.save_data;
        let best = save
            .score_entries
            .get(self.world.best_shot_index)
            .map_or(0, |e| e.score);
        let hi = best.max(task.score);
        let camera = &self.world.player.camera;
        let mut gui = |x: f32, y: f32, text: String, color: u32| {
            self.world.ascii.color = color;
            self.world
                .ascii
                .add_gui_string(crate::core::types::Float3::new(x, y, 0.0), text);
        };
        let y = self.world.player.player_position.y;
        let opacity: u32 = if y < 64.0 {
            0x40
        } else if y < 128.0 {
            ((((y - 64.0) as u32) * (0xff - 0x40)) >> 6) + 0x40
        } else {
            0xff
        };
        gui(128.0, 19.0, format!("HiScore {hi:07}"), (opacity << 24) | 0x00ff_ffff);
        gui(128.0, 32.0, format!("  Score {:07}", task.score), (opacity << 24) | 0x00ff_ffff);
        let photo_color = (opacity << 24) | 0x00df_efff;
        gui(
            409.0,
            19.0,
            format!("Photo {:02}/{:02}", camera.photo_index, camera.photo_limit),
            photo_color,
        );
        if scene.group != 10 {
            gui(
                472.0,
                32.0,
                format!("{:2}-{}", scene.group + 1, scene.scene + 1),
                photo_color,
            );
        } else {
            gui(472.0, 32.0, format!("EX-{}", scene.scene + 1), photo_color);
        }
    }

    fn title_vm(&self, script: i32) -> u32 {
        usize::try_from(script)
            .ok()
            .and_then(|i| self.title_vms.get(i))
            .copied()
            .unwrap_or(0)
    }

    fn store_title_vm(&mut self, script: i32, id: u32) {
        if let Ok(i) = usize::try_from(script)
            && let Some(slot) = self.title_vms.get_mut(i)
        {
            *slot = id;
        }
    }

    fn create_title_vm(&mut self, script: i32, layer: u32) -> u32 {
        let Some(loaded) = self.title_loaded else {
            return 0;
        };
        let id = self.world.anm.create_vm_variant0(loaded, script, layer);
        self.store_title_vm(script, id);
        id
    }

    fn create_title_vm_at(&mut self, script: i32, pos: crate::core::types::Float3) -> u32 {
        let Some(loaded) = self.title_loaded else {
            return 0;
        };
        let id = self.world.anm.create_vm_at_screen(loaded, script, pos, 0);
        self.store_title_vm(script, id);
        id
    }

    fn create_version_badge(&mut self) -> u32 {
        let Some(loaded) = self.title_v_loaded else {
            return 0;
        };
        let id = self
            .world
            .anm
            .create_vm_variant0(loaded, 0, TITLE_DRAW_LAYER_FULL);
        self.title_version_vm = id;
        id
    }

    fn set_title_interrupt(&mut self, script: i32, interrupt: i16) {
        let id = self.title_vm(script);
        if id != 0 {
            self.world.anm.set_pending_interrupt(id, interrupt);
        }
    }

    fn set_version_interrupt(&mut self, interrupt: i16) {
        if self.title_version_vm != 0 {
            self.world
                .anm
                .set_pending_interrupt(self.title_version_vm, interrupt);
        }
    }

    /// `FrontEndController::Update`: keep each right-hand background sprite
    /// aligned 512 pixels after its left-hand partner and copy its tint.
    fn sync_title_backgrounds(&mut self) {
        for (left_script, right_script) in [
            (TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_SCRIPT_MAIN_BG_RIGHT),
            (TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_SCRIPT_SUBMENU_BG_RIGHT),
        ] {
            let left = self.title_vm(left_script);
            let right = self.title_vm(right_script);
            if left == 0 || right == 0 {
                continue;
            }
            let Some(lvm) = self.world.anm.get_vm_mut(left) else {
                continue;
            };
            let mut pos = lvm.position;
            pos.x += 512.0;
            let color = lvm.primary_color;
            if let Some(rvm) = self.world.anm.get_vm_mut(right) {
                rvm.position = pos;
                rvm.primary_color = color;
            }
        }
    }

    fn create_title_scene_vms(&mut self) {
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_LOGO, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBTITLE, TITLE_DRAW_LAYER_FULL);
        self.create_version_badge();
        self.create_title_vm(TITLE_SCRIPT_COPYRIGHT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_GRAIN_TOP, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_GRAIN_BOTTOM, TITLE_DRAW_LAYER_FULL);
    }

    fn create_title_menu_vms(&mut self) {
        let pos = |choice: usize| {
            crate::core::types::Float3::new(64.0, 130.0 + 38.0 * choice as f32, 0.0)
        };
        // Streak, dim-text and bright-text rows in the reference creation order.
        for script in 0..TITLE_MENU_CHOICE_COUNT as i32 {
            self.create_title_vm_at(script, pos(script as usize));
        }
        for choice in 0..TITLE_MENU_CHOICE_COUNT {
            self.create_title_vm_at(12 + choice as i32, pos(choice));
        }
        for choice in 0..TITLE_MENU_CHOICE_COUNT {
            self.create_title_vm_at(6 + choice as i32, pos(choice));
        }
    }

    fn close_title_main_menu(&mut self) {
        for script in 0..18 {
            self.set_title_interrupt(script, TITLE_MENU_ROW_DISMISS);
        }
        self.set_title_interrupt(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
    }

    fn setup_title_anm(&mut self) {
        self.world.anm.clear_all_vms();
        self.title_vms = [0; TITLE_VM_SCRIPT_COUNT];
        self.title_version_vm = 0;
        self.create_title_scene_vms();
        self.create_title_menu_vms();
        self.title_idle_frames = 0;
        self.replay_attract = false;
        self.options_binding = self.cfg.bindings[0];
    }

    fn setup_submenu_title_anm(&mut self) {
        self.world.anm.clear_all_vms();
        self.title_vms = [0; TITLE_VM_SCRIPT_COUNT];
        self.title_version_vm = 0;
        self.create_title_scene_vms();
    }

    fn update_title_menu_selection(&mut self) {
        for choice in 0..TITLE_MENU_CHOICE_COUNT {
            let interrupt = if choice == self.menu_selection {
                TITLE_MENU_ROW_SELECT
            } else {
                TITLE_MENU_ROW_DESELECT
            };
            for group in 0..3i32 {
                let script = group * 6 + choice as i32;
                let id = self.title_vm(script);
                if id != 0 {
                    self.world.anm.set_pending_interrupt(id, interrupt);
                }
            }
        }
    }

    fn play_cue(&mut self, cue: i32) {
        self.world.sound.queue_effect(cue, 0);
    }

    fn set_option_digit_sprite(&mut self, script: i32, digit: i32) {
        let id = self.title_vm(script);
        if id != 0 {
            let _ = self
                .world
                .anm
                .set_vm_sprite_by_id(id, OPTIONS_ANM_SPRITE_ZERO + digit);
        }
    }

    fn set_title_draw_enabled(&mut self, script: i32, enabled: bool) {
        let id = self.title_vm(script);
        if id != 0 {
            self.world
                .anm
                .set_vm_flag_by_id(id, F_DRAW_ENABLED, enabled);
        }
    }

    fn update_options_binding_sprites(&mut self) {
        let b = self.options_binding;
        self.set_option_digit_sprite(0x72, b.photo_button as i32 / 10);
        self.set_option_digit_sprite(0x73, b.photo_button as i32 % 10);
        self.set_option_digit_sprite(0x74, b.aim_button as i32 / 10);
        self.set_option_digit_sprite(0x75, b.aim_button as i32 % 10);
        self.set_option_digit_sprite(0x76, b.menu_button as i32 / 10);
        self.set_option_digit_sprite(0x77, b.menu_button as i32 % 10);
    }

    fn update_options_window_mode_sprites(&mut self) {
        let (fullscreen_int, windowed_int) = if self.cfg.windowed == 0 {
            (OPTIONS_ANM_MODE_ACTIVE, OPTIONS_ANM_MODE_INACTIVE)
        } else {
            (OPTIONS_ANM_MODE_INACTIVE, OPTIONS_ANM_MODE_ACTIVE)
        };
        self.set_title_interrupt(0x78, fullscreen_int);
        self.set_title_interrupt(0x79, windowed_int);
    }

    fn update_options_volume_sprites(&mut self, bgm: bool, value: i32) {
        let base = if bgm { 0x7a } else { 0x7e };
        let hundreds = base;
        let tens = base + 1;
        let ones = base + 2;
        if value >= 100 {
            self.set_title_draw_enabled(hundreds, true);
            self.set_option_digit_sprite(hundreds, (value / 100) % 10);
        } else {
            self.set_title_draw_enabled(hundreds, false);
        }
        if value >= 10 {
            self.set_title_draw_enabled(tens, true);
            self.set_option_digit_sprite(tens, (value / 10) % 10);
        } else {
            self.set_title_draw_enabled(tens, false);
        }
        self.set_option_digit_sprite(ones, value % 10);
    }

    fn update_options_selection_sprites(&mut self) {
        let rows: [&[i32]; OPTIONS_ROW_COUNT] = [
            &[0x6b, 0x72, 0x73],
            &[0x6c, 0x74, 0x75],
            &[0x6d, 0x76, 0x77],
            &[0x6e, 0x78, 0x79],
            &[0x6f, 0x7a, 0x7b, 0x7c, 0x7d],
            &[0x70, 0x7e, 0x7f, 0x80, 0x81],
            &[0x71],
        ];
        for (item, scripts) in rows.iter().enumerate() {
            let interrupt = if item == self.menu_selection {
                OPTIONS_ANM_SELECT_ROW
            } else {
                OPTIONS_ANM_DESELECT_ROW
            };
            for &script in *scripts {
                self.set_title_interrupt(script, interrupt);
            }
        }
    }

    fn enter_options_menu(&mut self) {
        if self.title_loaded.is_none() {
            self.setup_submenu_title_anm();
            self.screen = Screen::Options;
            self.menu_selection = 0;
            return;
        }
        self.saved_title_selection = self.menu_selection;
        self.close_title_main_menu();
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_DIM_IN_SUBMENU);
        self.create_title_vm(OPTIONS_SCRIPT_HEADING, TITLE_DRAW_LAYER_FULL);
        for script in OPTIONS_SCRIPT_FIRST_ROW..=OPTIONS_SCRIPT_LAST_ROW {
            self.create_title_vm(script, TITLE_DRAW_LAYER_FULL);
        }
        self.menu_selection = 0;
        self.options_saved_windowed = self.cfg.windowed;
        self.options_binding = self.cfg.bindings[0];
        self.options_last_pad_button = OPTIONS_JOYSTICK_BUTTON_COUNT;
        self.update_options_window_mode_sprites();
        self.update_options_binding_sprites();
        self.update_options_volume_sprites(true, i32::from(self.cfg.music_volume));
        self.update_options_volume_sprites(false, i32::from(self.cfg.sfx_volume));
        self.screen = Screen::Options;
    }

    fn finish_options_menu(&mut self) {
        self.cfg.bindings[0] = self.options_binding;
        self.input.joystick_mapping = self.options_binding;
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        for script in OPTIONS_SCRIPT_HEADING..=OPTIONS_SCRIPT_LAST_ROW {
            self.set_title_interrupt(script, OPTIONS_ANM_DISMISS);
        }
        self.create_title_menu_vms();
        self.menu_selection = self.saved_title_selection.min(TITLE_MENU_CHOICE_COUNT - 1);
        self.screen = Screen::Title;
        self.save_config_only();
        if self.options_saved_windowed != self.cfg.windowed {
            self.pending_apply_windowed = Some(self.cfg.windowed);
        }
    }

    fn save_config_only(&mut self) {
        if self.settings.is_tool_run() {
            return;
        }
        let Some(dir) = self.save_dir.clone() else {
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("save dir {}: {e}", dir.display());
            return;
        }
        let _ = std::fs::write(dir.join("th095.cfg"), self.cfg.to_bytes());
    }

    fn play_title_music(&mut self) {
        if !self.audio.track_names().is_empty() {
            self.audio.play_bgm_name("th095_00.wav");
        }
    }

    fn save_progress(&mut self) {
        if self.settings.is_tool_run() {
            return;
        }
        let Some(dir) = self.save_dir.clone() else {
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("save dir {}: {e}", dir.display());
            return;
        }
        let _ = std::fs::write(dir.join("th095.cfg"), self.cfg.to_bytes());
        let Some(scene) = SCENE_DEFINITIONS.get(self.world.scene_index).copied() else {
            return;
        };
        let (score_bytes, bestshot) = self
            .world
            .save_data
            .serialize_score_file(Some(&scene), None);
        if let Err(e) = std::fs::write(dir.join("scoreth095.dat"), score_bytes) {
            log::warn!("scoreth095.dat: {e}");
        }
        if let Some((path, bytes)) = bestshot {
            let target = dir.join(path);
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&target, bytes) {
                log::warn!("{}: {e}", target.display());
            }
        }
    }

    fn begin_recording(&mut self) {
        self.replay_playback = None;
        self.replay_frame = 0;
        self.replay_recording = Some(ReplayRecording {
            frames: Vec::new(),
            fps_samples: Vec::new(),
            rng_seed: self.world.anm.rng.seed,
        });
    }

    fn start_scene_index_with_replay(&mut self, scene_index: usize, replay: Option<Replay>) {
        self.replay_attract = false;
        match self.load_scene(scene_index) {
            Ok(()) => {
                if let Some(scene) = SCENE_DEFINITIONS.get(scene_index) {
                    self.menu_group = scene.group;
                    self.menu_scene = scene.scene;
                }
                if let Some(replay) = replay {
                    let seed = replay.input.rng_seed;
                    self.world.anm.rng = crate::core::rng::Rng::seeded(seed);
                    self.world.task.replay_mode = ReplayMode::Playback;
                    self.replay_playback = Some(replay);
                    self.replay_frame = 0;
                    self.replay_recording = None;
                } else {
                    self.begin_recording();
                }
                self.screen = Screen::Playing;
                self.menu_selection = 0;
            }
            Err(e) => {
                log::error!("scene {scene_index} start failed: {e:#}");
            }
        }
    }

    fn start_scene_index(&mut self, scene_index: usize) {
        self.start_scene_index_with_replay(scene_index, None);
    }

    fn retry_scene(&mut self) {
        let index = self.world.scene_index;
        self.start_scene_index(index);
    }

    fn build_result_replay(&self, recording: ReplayRecording) -> Option<Replay> {
        if recording.frames.is_empty() {
            return None;
        }
        let scene = SCENE_DEFINITIONS
            .get(self.world.scene_index)
            .copied()
            .unwrap_or(SCENE_DEFINITIONS[0]);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i32);
        let mut replay_name = [b' '; 9];
        replay_name[RESULT_NAME_LENGTH] = 0;
        Some(Replay {
            header: ReplayFileHeader::default(),
            input: ReplayInputData {
                score_entry_index: scene.score_entry_index as u16,
                scene_group: scene.group as i8,
                scene_index: scene.scene as i8,
                rng_seed: recording.rng_seed,
                unknown_006: 0,
                replay_name,
                timestamp,
                score: self.world.task.score,
                recorded_configuration: self.cfg,
                slow_rate: self.fps_sampler.slow_rate(),
                unknown_0e4: [0; 0x0c],
                input_stream_size: 0,
                fps_stream_size: 0,
            },
            fps_samples: recording.fps_samples,
            frames: recording.frames,
        })
    }

    fn save_result_replay(&mut self) {
        let Some(mut replay) = self.result_replay_source.clone() else {
            log::warn!("no replay source to save");
            return;
        };
        replay.input.replay_name = self.result_replay_name;
        if let Some(dir) = self.save_dir.clone() {
            let replay_dir = dir.join("replay");
            let _ = std::fs::create_dir_all(&replay_dir);
            let path = replay_dir.join(format!("th95_{:02}.rpy", self.menu_selection + 1));
            if let Err(e) = std::fs::write(&path, replay.to_bytes()) {
                log::warn!("replay write {}: {e}", path.display());
            } else {
                log::info!("replay saved: {}", path.display());
            }
        }
        self.world.save_data.profile.replay_name = self.result_replay_name;
        self.save_progress();
        self.refresh_replay_slots();
    }

    fn set_anm_texture(
        &mut self,
        loaded: LoadedId,
        index: usize,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        label: &str,
    ) {
        let Some(texture) = self
            .world
            .anm
            .loaded(loaded)
            .and_then(|anm| anm.textures.get(index))
            .copied()
        else {
            return;
        };
        self.recorder.set_texture(
            texture,
            TextureData {
                width,
                height,
                rgba: rgba.into(),
                label: Some(label.to_owned()),
            },
        );
    }

    fn capture_result_background(&mut self) {
        let Some(loaded) = self.pause_loaded else {
            return;
        };
        let frame = self.gfx.read_frame().ok().map(|img| {
            let (w, h) = (img.width(), img.height());
            (w, h, img.into_raw())
        });
        let source = frame.or_else(|| {
            self.world.last_frame_rgba.as_ref().map(|rgba| {
                (
                    self.world.last_frame_width,
                    self.world.last_frame_height,
                    rgba.clone(),
                )
            })
        });
        let mut out = vec![0u8; 128 * 128 * 4];
        if let Some((sw, sh, data)) = source {
            let sw = sw as usize;
            let sh = sh as usize;
            if sw > 0 && sh > 0 && data.len() >= sw * sh * 4 {
                let left = 128.min(sw.saturating_sub(1));
                let top = 16.min(sh.saturating_sub(1));
                let right = 512.min(sw);
                let bottom = 464.min(sh);
                let crop_w = right.saturating_sub(left).max(1);
                let crop_h = bottom.saturating_sub(top).max(1);
                for y in 0..128usize {
                    let sy = top + (((2 * y + 1) * crop_h) / 256).min(crop_h - 1);
                    for x in 0..128usize {
                        let sx = left + (((2 * x + 1) * crop_w) / 256).min(crop_w - 1);
                        let si = (sy * sw + sx) * 4;
                        let di = (y * 128 + x) * 4;
                        if si + 4 <= data.len() {
                            out[di..di + 4].copy_from_slice(&data[si..si + 4]);
                        }
                    }
                }
            }
        }
        self.set_anm_texture(loaded, 0, 128, 128, out, "result_capture");
    }

    fn create_result_vm(&mut self, slot: usize, script: i32) {
        let Some(loaded) = self.pause_loaded else {
            return;
        };
        if slot >= RESULT_VM_COUNT {
            return;
        }
        let id = self.world.anm.create_vm_variant0(loaded, script, 0);
        self.result_vms[slot] = id;
        // Reference result-screen VMs are updated by ResultScreen::Update while
        // the main gameplay ANM manager is frozen (PhotoGameTask returns BREAK).
        if id != 0 {
            self.world.anm.set_vm_flag_by_id(id, F_FLAG28, true);
        }
    }

    fn finish_result_vms(&mut self) {
        for id in std::mem::take(&mut self.result_vms) {
            if id != 0 {
                self.world.anm.mark_for_deletion(id);
            }
        }
        if self.result_photo_vm != 0 {
            self.world.anm.mark_for_deletion(self.result_photo_vm);
        }
        if self.result_photo_transition_vm != 0 {
            self.world.anm.mark_for_deletion(self.result_photo_transition_vm);
        }
        self.result_photo_vm = 0;
        self.result_photo_transition_vm = 0;
    }

    /// Rebuild draw layers with main-manager gameplay VMs frozen while the
    /// result screen's bypass VMs (and success-result captured photos) run.
    fn refresh_result_anm_layers(&mut self) {
        self.world.anm.suppress_vm_update = true;
        self.world.anm.suppress_vm_draw = false;
        self.world.anm.update_primary();
        self.world.anm.update_secondary();
    }

    fn update_result_selection(&mut self, first: usize, count: usize, selected: usize) {
        for i in 0..count {
            let slot = first + i;
            let Some(&id) = self.result_vms.get(slot) else {
                continue;
            };
            if id == 0 {
                continue;
            }
            let interrupt = if i == selected {
                PAUSE_INTERRUPT_SELECT
            } else {
                PAUSE_INTERRUPT_DESELECT
            };
            self.world.anm.set_pending_interrupt(id, interrupt);
        }
    }

    fn enter_pause_menu(&mut self) {
        self.saved_game_speed = crate::core::timer::anm_game_speed();
        crate::core::timer::set_anm_game_speed(1.0);
        if self.pause_loaded.is_none() {
            self.screen = Screen::Paused;
            self.menu_selection = 0;
            return;
        }
        self.world.task.result_screen_active = true;
        self.world.task.reset_fps_sample = true;
        self.result_vms = [0; RESULT_VM_COUNT];
        self.capture_result_background();
        self.create_result_vm(RESULT_VM_PAUSE_CAPTURE, PAUSE_SCRIPT_PAUSE_CAPTURE);
        self.create_result_vm(RESULT_VM_PAUSE_TITLE, PAUSE_SCRIPT_PAUSE_TITLE);
        self.create_result_vm(RESULT_VM_PAUSE_RESUME, PAUSE_SCRIPT_PAUSE_RESUME);
        self.create_result_vm(RESULT_VM_PAUSE_RETRY, PAUSE_SCRIPT_PAUSE_RETRY);
        self.create_result_vm(RESULT_VM_PAUSE_QUIT, PAUSE_SCRIPT_PAUSE_QUIT);
        self.result_kind = 1;
        self.result_menu_first = RESULT_VM_PAUSE_RESUME;
        self.result_menu_count = 3;
        self.result_next_disabled = false;
        self.menu_selection = 0;
        self.result_flow = 0;
        self.result_exit_action = RESULT_EXIT_NONE;
        self.screen = Screen::Paused;
        self.refresh_result_anm_layers();
    }

    fn fade_result_menu(&mut self, first: usize) {
        for index in first..RESULT_VM_COUNT {
            let id = self.result_vms[index];
            if id != 0 {
                self.world
                    .anm
                    .set_pending_interrupt(id, PAUSE_INTERRUPT_FADE_OUT);
            }
        }
        if self.result_photo_vm != 0 {
            self.world
                .anm
                .set_pending_interrupt(self.result_photo_vm, PHOTO_RESULT_PREVIEW_DISMISS);
        }
    }

    fn fade_all_result_menu(&mut self) {
        for id in self.result_vms.iter().copied() {
            if id != 0 {
                self.world
                    .anm
                    .set_pending_interrupt(id, PAUSE_INTERRUPT_FADE_OUT);
            }
        }
    }

    fn begin_result_exit(&mut self, action: u8) {
        self.result_exit_action = action;
        self.result_flow = 3;
        self.result_flow_timer = 0;
    }

    /// Returns true while an exit animation/transition is in progress.
    fn step_result_exit(&mut self) -> bool {
        if self.result_flow != 3 {
            return false;
        }
        self.result_flow_timer = self.result_flow_timer.wrapping_add(1);
        if self.result_flow_timer < RESULT_MENU_EXIT_FRAMES {
            return true;
        }
        let action = std::mem::replace(&mut self.result_exit_action, RESULT_EXIT_NONE);
        self.result_flow = 0;
        self.result_flow_timer = 0;
        self.complete_result_exit(action);
        true
    }

    fn clear_result_state(&mut self) {
        self.finish_result_vms();
        self.result_kind = 0;
        self.result_flow = 0;
        self.result_exit_action = RESULT_EXIT_NONE;
        self.result_flow_timer = 0;
        self.world.task.result_screen_active = false;
        self.world.anm.suppress_vm_update = false;
    }

    fn complete_result_exit(&mut self, action: u8) {
        crate::core::timer::set_anm_game_speed(1.0);
        self.world.task.reset_fps_sample = true;
        match action {
            RESULT_EXIT_PAUSE_RESUME => {
                self.finish_pause_resume();
                self.save_progress();
            }
            RESULT_EXIT_RETRY => {
                self.clear_result_state();
                self.save_progress();
                self.retry_scene();
            }
            RESULT_EXIT_TITLE => {
                self.clear_result_state();
                self.return_to_title();
            }
            RESULT_EXIT_SCENE_SELECT => {
                self.clear_result_state();
                self.return_to_scene_select();
            }
            RESULT_EXIT_NEXT_SCENE => {
                let next = SCENE_DEFINITIONS
                    .get(self.world.scene_index)
                    .copied()
                    .and_then(|scene| {
                        let next_scene = scene.scene + 1;
                        SCENE_DEFINITIONS
                            .iter()
                            .position(|def| def.group == scene.group && def.scene == next_scene)
                            .map(|index| (next_scene, index))
                    });
                self.clear_result_state();
                if let Some((next_scene, index)) = next {
                    self.world.save_data.profile.last_selected_scene = next_scene as i16;
                    self.save_progress();
                    self.start_scene_index(index);
                } else {
                    self.return_to_scene_select();
                }
            }
            RESULT_EXIT_REPLAY_RESTART => {
                self.clear_result_state();
                let replay = self.result_replay_restart.clone();
                let Some(replay) = replay else {
                    self.reenter_replay_browser();
                    return;
                };
                let scene_index = SCENE_DEFINITIONS
                    .iter()
                    .position(|d| {
                        d.score_entry_index == replay.input.score_entry_index as usize
                            || (d.group as i8 == replay.input.scene_group
                                && d.scene as i8 == replay.input.scene_index)
                    })
                    .unwrap_or(self.world.scene_index);
                self.start_scene_index_with_replay(scene_index, Some(replay));
            }
            RESULT_EXIT_REPLAY_EXIT => {
                self.clear_result_state();
                self.exit_replay_playback();
            }
            RESULT_EXIT_SAVE_REPLAY => {
                self.result_exit_action = RESULT_EXIT_NONE;
                self.enter_replay_slot_select();
                self.screen_timer = 0;
            }
            _ => {}
        }
    }

    fn finish_pause_resume(&mut self) {
        self.clear_result_state();
        crate::core::timer::set_anm_game_speed(self.saved_game_speed);
        self.screen = Screen::Playing;
        self.menu_selection = 0;
    }

    fn move_result_cursor(&mut self, delta: isize) -> bool {
        if self.result_menu_count == 0 {
            return false;
        }
        let previous = self.menu_selection;
        let count = self.result_menu_count as isize;
        let mut next = self.menu_selection as isize;
        for _ in 0..self.result_menu_count {
            next = (next + delta).rem_euclid(count);
            let disabled_next = self.result_next_disabled && next == 1 && self.result_kind == 3;
            if !disabled_next {
                break;
            }
        }
        self.menu_selection = next as usize;
        if self.menu_selection != previous {
            self.play_cue(SOUND_MOVE_MENU);
            self.update_result_selection(
                self.result_menu_first,
                self.result_menu_count,
                self.menu_selection,
            );
            true
        } else {
            false
        }
    }

    fn enter_result(&mut self) {
        self.saved_game_speed = crate::core::timer::anm_game_speed();
        crate::core::timer::set_anm_game_speed(1.0);
        self.world.task.result_screen_active = true;
        self.world.task.reset_fps_sample = true;
        let slow_rate = self.fps_sampler.slow_rate();
        let playback = self.replay_playback.is_some();
        let replay_restart = self.replay_playback.clone();
        let success = self.world.task.photo_limit_transition_complete
            && !self.world.task.player_death_transition_complete;
        self.replay_playback = None;
        self.replay_frame = 0;
        if !playback {
            if success {
                let index = self.world.best_shot_index;
                if let Some(entry) = self.world.save_data.score_entries.get_mut(index) {
                    entry.record_header.magic = SCENE_SCORE_RECORD_MAGIC;
                    entry.record_header.version = SCENE_SCORE_RECORD_VERSION;
                    entry.record_header.size = SCENE_SCORE_RECORD_SIZE as u32;
                    entry.index = index as i32;
                    entry.flag_bits.set_captured(true);
                    if entry.score < self.world.task.score {
                        entry.score = self.world.task.score;
                        entry.high_score_slow_rate = slow_rate;
                    }
                }
            }
            self.result_replay_source = self
                .replay_recording
                .take()
                .and_then(|recording| self.build_result_replay(recording));
            self.save_progress();
        } else {
            self.result_replay_source = None;
        }
        self.replay_recording = None;
        self.result_flow = 0;
        self.result_flow_timer = 0;
        self.result_keyboard_selection = 0;
        self.result_name_cursor = 0;
        self.result_replay_name = [b' '; 9];
        self.result_cleared = success;
        self.result_replay_restart = if playback { replay_restart } else { None };
        self.result_notification_timer = 0;
        self.result_photo_vm = 0;
        self.result_photo_transition_vm = 0;
        self.result_photo_cursor = -1;
        self.result_photo_count = 0;
        self.result_vms = [0; RESULT_VM_COUNT];
        self.result_exit_action = RESULT_EXIT_NONE;
        self.result_next_disabled = false;
        if self.pause_loaded.is_some() {
            self.capture_result_background();
            if playback {
                if success {
                    self.create_result_vm(RESULT_VM_SUCCESS_CAPTURE, PAUSE_SCRIPT_SUCCESS_CAPTURE);
                    self.create_result_vm(RESULT_VM_SUCCESS_TITLE, PAUSE_SCRIPT_SUCCESS_TITLE);
                    self.result_kind = RESULT_NON_RECORD_PHOTO_MENU_KIND;
                } else {
                    self.create_result_vm(RESULT_VM_FAILED_CAPTURE, PAUSE_SCRIPT_FAILED_CAPTURE);
                    self.create_result_vm(RESULT_VM_FAILED_TITLE, PAUSE_SCRIPT_FAILED_TITLE);
                    self.result_kind = 4;
                }
                self.create_result_vm(
                    RESULT_VM_PLAYBACK_RESULT_REPLAY,
                    PAUSE_SCRIPT_PLAYBACK_RESULT_REPLAY,
                );
                self.create_result_vm(
                    RESULT_VM_PLAYBACK_RESULT_END,
                    PAUSE_SCRIPT_PLAYBACK_RESULT_END,
                );
                self.result_menu_first = RESULT_VM_PLAYBACK_RESULT_REPLAY;
                self.result_menu_count = 2;
                self.menu_selection = 1;
            } else if success {
                self.create_result_vm(RESULT_VM_SUCCESS_CAPTURE, PAUSE_SCRIPT_SUCCESS_CAPTURE);
                self.create_result_vm(RESULT_VM_SUCCESS_TITLE, PAUSE_SCRIPT_SUCCESS_TITLE);
                self.create_result_vm(RESULT_VM_SUCCESS_RETRY, PAUSE_SCRIPT_SUCCESS_RETRY);
                self.create_result_vm(
                    RESULT_VM_SUCCESS_NEXT_SCENE,
                    PAUSE_SCRIPT_SUCCESS_NEXT_SCENE,
                );
                self.create_result_vm(RESULT_VM_SUCCESS_RETURN, PAUSE_SCRIPT_SUCCESS_RETURN);
                self.create_result_vm(
                    RESULT_VM_SUCCESS_SAVE_REPLAY,
                    PAUSE_SCRIPT_SUCCESS_SAVE_REPLAY,
                );
                if let Some(scene) = SCENE_DEFINITIONS.get(self.world.scene_index) {
                    self.result_next_disabled =
                        scene.scene >= scene_groups()[scene.group].len().saturating_sub(1);
                }
                if self.result_next_disabled {
                    let id = self.result_vms[RESULT_VM_SUCCESS_NEXT_SCENE];
                    if let Some(vm) = self.world.anm.get_vm_mut(id) {
                        vm.primary_color =
                            crate::core::types::Color::from_argb(RESULT_DISABLED_ITEM_COLOR);
                    }
                }
                self.result_kind = 3;
                self.result_menu_first = RESULT_VM_SUCCESS_RETRY;
                self.result_menu_count = 4;
                self.menu_selection = 2;
            } else {
                self.create_result_vm(RESULT_VM_FAILED_CAPTURE, PAUSE_SCRIPT_FAILED_CAPTURE);
                self.create_result_vm(RESULT_VM_FAILED_TITLE, PAUSE_SCRIPT_FAILED_TITLE);
                self.create_result_vm(RESULT_VM_FAILED_RETRY, PAUSE_SCRIPT_FAILED_RETRY);
                self.create_result_vm(RESULT_VM_FAILED_QUIT, PAUSE_SCRIPT_FAILED_QUIT);
                self.create_result_vm(
                    RESULT_VM_FAILED_SAVE_REPLAY,
                    PAUSE_SCRIPT_FAILED_SAVE_REPLAY,
                );
                self.result_kind = 2;
                self.result_menu_first = RESULT_VM_FAILED_RETRY;
                self.result_menu_count = 3;
                self.menu_selection = 0;
            }
        } else {
            self.result_kind = 0;
            self.menu_selection = 0;
        }
        if self.pause_loaded.is_some() && success {
            self.prepare_result_best_shot();
        }
        if self.pause_loaded.is_some() && self.result_kind != 0 {
            self.refresh_result_anm_layers();
        }
        self.screen = Screen::Result;
        log::info!(
            "result screen entered at frame {} (success={}, playback={})",
            self.frame,
            success,
            playback
        );
        self.audio.stop_bgm();
    }

    fn refresh_replay_slots(&mut self) {
        let mut slots: Vec<Option<ReplaySlot>> = vec![None; REPLAY_BROWSER_SLOT_COUNT];
        let Some(dir) = self.save_dir.clone() else {
            self.replay_slots = slots;
            return;
        };
        let replay_dir = dir.join("replay");
        for (index, slot) in slots
            .iter_mut()
            .enumerate()
            .take(REPLAY_NUMBERED_SLOT_COUNT)
        {
            let name = format!("th95_{:02}.rpy", index + 1);
            let file = replay_dir.join(&name);
            let parsed = std::fs::read(&file)
                .ok()
                .and_then(|raw| Replay::parse(&raw));
            if let Some(replay) = parsed {
                *slot = Some(ReplaySlot {
                    name,
                    file,
                    input: replay.input,
                });
            }
        }
        if let Ok(read) = std::fs::read_dir(&replay_dir) {
            let mut files: Vec<_> = read
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.len() == 15
                        && name.starts_with("th95_ud")
                        && name.ends_with(".rpy")
                    {
                        Some((name, entry.path()))
                    } else {
                        None
                    }
                })
                .collect();
            files.sort_by(|a, b| a.0.cmp(&b.0));
            for (offset, (name, file)) in files.into_iter().enumerate() {
                let slot = REPLAY_NUMBERED_SLOT_COUNT + offset;
                if slot >= REPLAY_BROWSER_SLOT_COUNT {
                    break;
                }
                let parsed = std::fs::read(&file)
                    .ok()
                    .and_then(|raw| Replay::parse(&raw));
                if let Some(replay) = parsed {
                    slots[slot] = Some(ReplaySlot {
                        name,
                        file,
                        input: replay.input,
                    });
                }
            }
        }
        self.replay_slots = slots;
    }

    fn enter_replay_browser(&mut self) {
        self.saved_title_selection = self.menu_selection;
        if self.title_loaded.is_none() {
            self.refresh_replay_slots();
            self.setup_submenu_title_anm();
            self.screen = Screen::Replay;
            self.menu_selection = 0;
            return;
        }
        self.refresh_replay_slots();
        self.close_title_main_menu();
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_DIM_IN_SUBMENU);
        self.create_title_vm(REPLAY_BROWSER_SCRIPT_HEADING, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(REPLAY_BROWSER_SCRIPT_NAVIGATION_HINT, TITLE_DRAW_LAYER_FULL);
        self.menu_selection = 0;
        self.replay_page = (self.replay_saved_selection / REPLAY_BROWSER_ROWS_PER_PAGE)
            % REPLAY_BROWSER_PAGE_COUNT;
        self.replay_row = self.replay_saved_selection % REPLAY_BROWSER_ROWS_PER_PAGE;
        self.screen = Screen::Replay;
    }

    fn reenter_replay_browser(&mut self) {
        crate::core::timer::set_anm_game_speed(1.0);
        let saved_title = self.saved_title_selection;
        self.setup_title_anm();
        self.menu_selection = saved_title.min(TITLE_MENU_CHOICE_COUNT - 1);
        self.enter_replay_browser();
    }

    fn exit_replay_browser(&mut self) {
        self.play_cue(SOUND_BACK);
        self.set_title_interrupt(
            REPLAY_BROWSER_SCRIPT_HEADING,
            REPLAY_BROWSER_ANM_DISMISS,
        );
        self.set_title_interrupt(
            REPLAY_BROWSER_SCRIPT_NAVIGATION_HINT,
            REPLAY_BROWSER_ANM_DISMISS,
        );
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.create_title_menu_vms();
        self.menu_selection = self
            .saved_title_selection
            .min(TITLE_MENU_CHOICE_COUNT - 1);
        self.screen = Screen::Title;
    }

    fn return_to_title(&mut self) {
        self.save_progress();
        crate::core::timer::set_anm_game_speed(1.0);
        self.world.anm.clear_all_vms();
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        self.world.task = PhotoTask::new();
        self.world.last_frame_rgba = None;
        self.replay_recording = None;
        self.replay_playback = None;
        self.replay_attract = false;
        self.setup_title_anm();
        self.screen = Screen::Title;
        self.menu_selection = 0;
        self.play_title_music();
    }

    fn return_to_scene_select(&mut self) {
        self.save_progress();
        crate::core::timer::set_anm_game_speed(1.0);
        self.world.anm.clear_all_vms();
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        self.world.task = PhotoTask::new();
        self.world.last_frame_rgba = None;
        self.replay_recording = None;
        self.replay_playback = None;
        let saved = self.saved_title_selection;
        self.setup_title_anm();
        self.menu_selection = saved.min(TITLE_MENU_CHOICE_COUNT - 1);
        self.screen = Screen::Title;
        self.enter_scene_select();
    }

    fn menu_nav(&mut self) -> u16 {
        self.input.pressed | self.input.repeated
    }

    fn menu_confirm(&self) -> bool {
        self.input.pressed & (ENTER | PHOTO) != 0
    }

    fn menu_cancel(&self) -> bool {
        self.input.pressed & (MENU | AIM) != 0
    }

    fn start_title_attract_demo(&mut self, index: usize) {
        let path = format!("demo/demo{index}.rpy");
        let Some(raw) = self.source.read(&path) else {
            log::warn!("title attract demo missing: {path}");
            return;
        };
        let Some(replay) = Replay::parse(&raw) else {
            log::warn!("title attract demo invalid: {path}");
            return;
        };
        let scene_index = SCENE_DEFINITIONS
            .iter()
            .position(|d| {
                d.score_entry_index == replay.input.score_entry_index as usize
                    || (d.group as i8 == replay.input.scene_group
                        && d.scene as i8 == replay.input.scene_index)
            })
            .unwrap_or(0);
        self.start_scene_index_with_replay(scene_index, Some(replay));
        if self.screen == Screen::Playing {
            self.replay_attract = true;
            self.world.front.show_demo_badge(&mut self.world.anm);
        }
    }

    fn exit_replay_playback(&mut self) {
        if self.replay_attract {
            self.replay_attract = false;
            self.return_to_title();
        } else {
            self.reenter_replay_browser();
        }
    }

    fn step_title(&mut self) {
        if self.title_loaded.is_some() {
            if self.screen_timer < TITLE_MENU_OPEN_FRAMES {
                return;
            }
            if self.screen_timer == TITLE_MENU_OPEN_FRAMES {
                self.update_title_menu_selection();
            }
        }
        let previous = self.menu_selection;
        if self.menu_nav() & UP != 0 {
            self.menu_selection =
                (self.menu_selection + TITLE_MENU_CHOICE_COUNT - 1) % TITLE_MENU_CHOICE_COUNT;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % TITLE_MENU_CHOICE_COUNT;
        }
        if previous != self.menu_selection {
            self.play_cue(SOUND_MOVE_MENU);
            self.update_title_menu_selection();
        }
        if self.title_loaded.is_some() {
            if self.input.current & DEMO_INTERRUPT != 0 {
                self.title_idle_frames = 0;
            } else {
                self.title_idle_frames = self.title_idle_frames.saturating_add(1);
                if self.title_idle_frames >= TITLE_ATTRACT_IDLE_FRAMES {
                    self.title_idle_frames = 0;
                    let demo = self.title_next_demo;
                    self.title_next_demo = (self.title_next_demo + 1) % TITLE_ATTRACT_DEMO_COUNT;
                    self.start_title_attract_demo(demo);
                    return;
                }
            }
        }
        if self.menu_confirm() {
            self.play_cue(SOUND_SELECT);
            match self.menu_selection {
                0 => self.enter_scene_select(),
                1 => self.enter_replay_browser(),
                2 => self.enter_music_room(),
                3 => self.enter_options_menu(),
                4 => self.enter_help_menu(),
                5 => self.quit = true,
                _ => {}
            }
            return;
        }
        if self.input.pressed & (MENU | AIM) != 0 {
            self.play_cue(SOUND_BACK);
            if self.menu_selection == 5 {
                self.quit = true;
            } else {
                self.menu_selection = 5;
                self.update_title_menu_selection();
            }
        }
    }

    fn enter_music_room(&mut self) {
        self.saved_title_selection = self.menu_selection;
        if self.title_loaded.is_none() {
            self.setup_submenu_title_anm();
            self.screen = Screen::MusicRoom;
            self.menu_selection = 0;
            return;
        }
        self.close_title_main_menu();
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(0x17, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_DIM_IN_SUBMENU);

        self.music_description_vms = [0; 8];
        for index in 0..self.music_entries.len().min(0x8f - 0x83 + 1) {
            self.create_title_vm(0x83 + index as i32, TITLE_DRAW_LAYER_FULL);
        }
        if let Some(text_loaded) = self.world.text_anm {
            for line in 0..8usize {
                self.music_description_vms[line] = self
                    .world
                    .anm
                    .create_vm_variant0(text_loaded, 1 + line as i32, TITLE_DRAW_LAYER_FULL);
            }
        }
        self.menu_selection = 0;
        self.music_state = 1;
        self.music_timer = 0;
        self.screen = Screen::MusicRoom;
    }

    fn exit_music_room(&mut self) {
        let track_count = self.music_entries.len();
        for index in 0..track_count.min(0x8f - 0x83 + 1) {
            self.set_title_interrupt(0x83 + index as i32, 1);
        }
        for line in 0..8usize {
            let id = self.music_description_vms[line];
            if id != 0 {
                self.world.anm.set_pending_interrupt(id, 1);
            }
        }
        self.play_cue(SOUND_BACK);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(0x17, 1);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.create_title_menu_vms();
        self.menu_selection = self
            .saved_title_selection
            .min(TITLE_MENU_CHOICE_COUNT - 1);
        self.music_state = 0;
        self.music_timer = 0;
        self.screen = Screen::Title;
        self.play_title_music();
    }

    fn update_music_track_selection(&mut self) {
        let track_count = self.music_entries.len().min(0x8f - 0x83 + 1);
        for index in 0..track_count {
            let id = self.title_vm(0x83 + index as i32);
            if id == 0 {
                continue;
            }
            let interrupt = if index != self.menu_selection { 3 } else { 2 };
            self.world.anm.set_pending_interrupt(id, interrupt);
        }
    }

    fn step_music_room(&mut self) {
        if self.title_loaded.is_none() {
            self.step_music_room_fallback();
            return;
        }
        let track_count = self.music_entries.len().min(0x8f - 0x83 + 1);
        if track_count == 0 {
            if self.input.pressed & (MENU | AIM | ENTER | PHOTO) != 0 {
                self.exit_music_room();
            }
            return;
        }
        if self.menu_selection >= track_count {
            self.menu_selection = track_count - 1;
        }
        match self.music_state {
            1 => {
                if self.music_timer >= 2 && self.music_timer.is_multiple_of(2) {
                    let line = ((self.music_timer - 2) / 2) as usize;
                    if line < track_count {
                        let title = self.music_entries[line].title.clone();
                        let id = self.title_vm(0x83 + line as i32);
                        if id != 0 {
                            self.world
                                .anm
                                .set_vm_text_by_id(id, 0x00df_dfff, &title, 1);
                            let interrupt = if line == self.menu_selection { 2 } else { 3 };
                            self.world.anm.set_pending_interrupt(id, interrupt);
                        }
                    }
                }
                if self.music_timer >= 30 {
                    self.music_state = 2;
                    self.music_timer = 0;
                }
            }
            2 => {
                if (10..26).contains(&self.music_timer)
                    && self.music_timer.is_multiple_of(2)
                {
                    let line = ((self.music_timer - 10) / 2) as usize;
                    if line < 8 {
                        let desc = self.music_entries[self.menu_selection].descriptions[line].clone();
                        let id = self.music_description_vms[line];
                        if id != 0 {
                            self.world
                                .anm
                                .set_vm_text_by_id(id, 0x00df_dfff, &desc, 1);
                            self.world.anm.set_pending_interrupt(id, 2);
                        }
                    }
                }
                let previous = self.menu_selection;
                if self.menu_nav() & UP != 0 {
                    self.menu_selection = (self.menu_selection + track_count - 1) % track_count;
                }
                if self.menu_nav() & DOWN != 0 {
                    self.menu_selection = (self.menu_selection + 1) % track_count;
                }
                if previous != self.menu_selection {
                    self.play_cue(SOUND_MOVE_MENU);
                    self.update_music_track_selection();
                }
                if self.input.pressed & (ENTER | PHOTO) != 0 {
                    for line in 0..8usize {
                        let id = self.music_description_vms[line];
                        if id != 0 {
                            self.world.anm.set_pending_interrupt(id, 3);
                        }
                    }
                    self.music_timer = 0;
                    let path = self.music_entries[self.menu_selection].path.clone();
                    self.audio.play_bgm_name(&path);
                } else if self.input.pressed & (MENU | AIM) != 0 {
                    self.exit_music_room();
                    return;
                }
            }
            _ => {}
        }
        self.music_timer = self.music_timer.wrapping_add(1);
    }

    fn step_music_room_fallback(&mut self) {
        let tracks = self.audio.track_names();
        if tracks.is_empty() {
            if self.menu_cancel() || self.menu_confirm() {
                self.setup_title_anm();
                self.screen = Screen::Title;
                self.menu_selection = 0;
            }
            return;
        }
        let count = tracks.len();
        if self.menu_selection >= count {
            self.menu_selection = count - 1;
        }
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + count - 1) % count;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % count;
        }
        if self.menu_confirm() && self.menu_selection < count {
            let name = tracks[self.menu_selection].clone();
            self.audio.play_bgm_name(&name);
        }
        if self.menu_cancel() {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
            self.play_title_music();
        }
    }

    fn step_replay_browser(&mut self) {
        if self.title_loaded.is_none() {
            self.step_replay_browser_fallback();
            return;
        }
        if self.screen_timer < REPLAY_BROWSER_OPEN_FRAMES {
            return;
        }
        let previous_page = self.replay_page;
        if self.menu_nav() & LEFT != 0 {
            self.replay_page =
                (self.replay_page + REPLAY_BROWSER_PAGE_COUNT - 1) % REPLAY_BROWSER_PAGE_COUNT;
        }
        if self.menu_nav() & RIGHT != 0 {
            self.replay_page = (self.replay_page + 1) % REPLAY_BROWSER_PAGE_COUNT;
        }
        if previous_page != self.replay_page {
            self.play_cue(SOUND_MOVE_MENU);
        }
        let previous_row = self.replay_row;
        if self.menu_nav() & UP != 0 {
            self.replay_row =
                (self.replay_row + REPLAY_BROWSER_ROWS_PER_PAGE - 1)
                    % REPLAY_BROWSER_ROWS_PER_PAGE;
        }
        if self.menu_nav() & DOWN != 0 {
            self.replay_row = (self.replay_row + 1) % REPLAY_BROWSER_ROWS_PER_PAGE;
        }
        if previous_row != self.replay_row {
            self.play_cue(SOUND_MOVE_MENU);
        }
        if self.input.pressed & (ENTER | PHOTO) != 0 {
            let index = self.replay_page * REPLAY_BROWSER_ROWS_PER_PAGE + self.replay_row;
            let Some(slot) = self.replay_slots.get(index).cloned().flatten() else {
                self.play_cue(SOUND_INVALID);
                return;
            };
            let Some(raw) = std::fs::read(&slot.file).ok() else {
                self.play_cue(SOUND_INVALID);
                return;
            };
            let Some(replay) = Replay::parse(&raw) else {
                self.play_cue(SOUND_INVALID);
                return;
            };
            self.play_cue(SOUND_SELECT);
            self.replay_saved_selection = index;
            self.screen_timer = 0;
            let scene_index = SCENE_DEFINITIONS
                .iter()
                .position(|d| {
                    d.score_entry_index == replay.input.score_entry_index as usize
                        || (d.group as i8 == replay.input.scene_group
                            && d.scene as i8 == replay.input.scene_index)
                })
                .unwrap_or(0);
            self.start_scene_index_with_replay(scene_index, Some(replay));
        } else if self.input.pressed & (MENU | AIM) != 0 {
            self.exit_replay_browser();
        }
    }

    fn step_replay_browser_fallback(&mut self) {
        if self.menu_cancel() {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
            return;
        }
        let available: Vec<usize> = self
            .replay_slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.as_ref().map(|_| i))
            .collect();
        if available.is_empty() {
            return;
        }
        if self.menu_selection >= available.len() {
            self.menu_selection = 0;
        }
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + available.len() - 1) % available.len();
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % available.len();
        }
        if self.menu_confirm() {
            let slot = available[self.menu_selection];
            if let Some(entry) = self.replay_slots[slot].clone()
                && let Some(replay) = std::fs::read(&entry.file)
                    .ok()
                    .and_then(|raw| Replay::parse(&raw))
            {
                self.replay_saved_selection = slot;
                let scene_index = SCENE_DEFINITIONS
                    .iter()
                    .position(|d| {
                        d.score_entry_index == replay.input.score_entry_index as usize
                            || (d.group as i8 == replay.input.scene_group
                                && d.scene as i8 == replay.input.scene_index)
                    })
                    .unwrap_or(0);
                self.start_scene_index_with_replay(scene_index, Some(replay));
            }
        }
    }

    fn help_page_texture(&self) -> Option<TexId> {
        let loaded = self.title_loaded?;
        self.world
            .anm
            .loaded(loaded)?
            .textures
            .get(TITLE_ANM_TEXTURE_MENU_CONTENT)
            .copied()
    }

    fn set_help_page_texture(&mut self, rgba: Vec<u8>, width: u32, height: u32) {
        let Some(texture) = self.help_page_texture() else {
            return;
        };
        self.recorder.set_texture(
            texture,
            TextureData {
                width,
                height,
                rgba: rgba.into(),
                label: Some("help page".into()),
            },
        );
    }

    fn clear_help_page_texture(&mut self) {
        self.set_help_page_texture(vec![0u8; 512 * 512 * 4], 512, 512);
    }

    fn load_help_page(&mut self, page: usize) -> bool {
        let path = format!("help_{page:02}.anm");
        let Some(raw) = self.source.read(&path) else {
            log::warn!("missing help page {path}");
            return false;
        };
        let Ok(anm) = AnmFile::parse(raw) else {
            return false;
        };
        let Ok(mut textures) = anm.textures() else {
            return false;
        };
        let Some(texture) = textures.drain(..).flatten().next() else {
            return false;
        };
        self.set_help_page_texture(texture.rgba, texture.width, texture.height);
        true
    }

    fn update_help_topic_selection(&mut self) {
        for index in 0..HELP_PAGE_COUNT {
            let interrupt = if index == self.menu_selection {
                HELP_ANM_SELECT_TOPIC
            } else {
                HELP_ANM_DESELECT_TOPIC
            };
            self.set_title_interrupt(HELP_SCRIPT_TOPIC_FIRST + index as i32, interrupt);
        }
    }

    fn create_help_topic_vms(&mut self) {
        for index in 0..HELP_PAGE_COUNT {
            self.create_title_vm(HELP_SCRIPT_TOPIC_FIRST + index as i32, TITLE_DRAW_LAYER_FULL);
            let interrupt = if index == self.menu_selection {
                HELP_ANM_SELECT_TOPIC
            } else {
                HELP_ANM_DESELECT_TOPIC
            };
            self.set_title_interrupt(HELP_SCRIPT_TOPIC_FIRST + index as i32, interrupt);
        }
    }

    fn enter_help_menu(&mut self) {
        self.saved_title_selection = self.menu_selection;
        if self.title_loaded.is_none() {
            self.setup_submenu_title_anm();
            self.screen = Screen::Help;
            self.menu_selection = 0;
            return;
        }
        self.close_title_main_menu();
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(HELP_SCRIPT_HEADING, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_DIM_IN_SUBMENU);
        self.clear_help_page_texture();
        self.menu_selection = 0;
        self.create_help_topic_vms();
        self.help_page_vm = 0;
        self.help_state = 1;
        self.help_timer = 0;
        self.screen = Screen::Help;
    }

    fn exit_help_menu(&mut self) {
        self.play_cue(SOUND_BACK);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(HELP_SCRIPT_HEADING, HELP_ANM_DISMISS);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        for index in 0..HELP_PAGE_COUNT {
            self.set_title_interrupt(HELP_SCRIPT_TOPIC_FIRST + index as i32, HELP_ANM_DISMISS);
        }
        if self.help_page_vm != 0 {
            self.world
                .anm
                .set_pending_interrupt(self.help_page_vm, HELP_ANM_DISMISS);
            self.help_page_vm = 0;
        }
        self.create_title_menu_vms();
        self.menu_selection = self
            .saved_title_selection
            .min(TITLE_MENU_CHOICE_COUNT - 1);
        self.help_state = 0;
        self.help_timer = 0;
        self.screen = Screen::Title;
    }

    fn open_help_page(&mut self) {
        self.play_cue(SOUND_SELECT);
        for index in 0..HELP_PAGE_COUNT {
            self.set_title_interrupt(HELP_SCRIPT_TOPIC_FIRST + index as i32, HELP_ANM_DISMISS);
        }
        if self.help_page_vm != 0 {
            self.world
                .anm
                .set_pending_interrupt(self.help_page_vm, HELP_ANM_DISMISS);
        }
        self.load_help_page(self.menu_selection);
        self.help_page_vm = self.create_title_vm(HELP_SCRIPT_PAGE, TITLE_DRAW_LAYER_FULL);
        self.help_state = 2;
        self.help_timer = 0;
    }

    fn return_help_to_page_select(&mut self) {
        self.play_cue(SOUND_BACK);
        if self.help_page_vm != 0 {
            self.world
                .anm
                .set_pending_interrupt(self.help_page_vm, HELP_ANM_DISMISS);
            self.help_page_vm = 0;
        }
        self.create_help_topic_vms();
        self.help_state = 1;
        self.help_timer = 0;
    }

    fn step_help(&mut self) {
        if self.title_loaded.is_none() {
            if self.menu_cancel() || self.menu_confirm() {
                self.setup_title_anm();
                self.screen = Screen::Title;
                self.menu_selection = 0;
            }
            return;
        }
        match self.help_state {
            1 => {
                if self.help_timer >= HELP_MENU_INPUT_DELAY_FRAMES {
                    let previous = self.menu_selection;
                    if self.menu_nav() & UP != 0 {
                        self.menu_selection =
                            (self.menu_selection + HELP_PAGE_COUNT - 1) % HELP_PAGE_COUNT;
                    }
                    if self.menu_nav() & DOWN != 0 {
                        self.menu_selection = (self.menu_selection + 1) % HELP_PAGE_COUNT;
                    }
                    if previous != self.menu_selection {
                        self.play_cue(SOUND_MOVE_MENU);
                        self.update_help_topic_selection();
                    }
                    if self.input.pressed & (ENTER | PHOTO) != 0 {
                        self.open_help_page();
                    } else if self.input.pressed & (MENU | AIM) != 0 {
                        self.exit_help_menu();
                        return;
                    }
                }
            }
            2 => {
                if self.help_timer >= HELP_MENU_INPUT_DELAY_FRAMES {
                    if self.input.pressed & RIGHT != 0
                        && self.menu_selection < HELP_PAGE_COUNT - 1
                    {
                        self.play_cue(SOUND_TAKE_PHOTO);
                        self.menu_selection += 1;
                        self.open_help_page();
                    } else if self.input.pressed & LEFT != 0 && self.menu_selection > 0 {
                        self.play_cue(SOUND_TAKE_PHOTO);
                        self.menu_selection -= 1;
                        self.open_help_page();
                    } else if self.input.pressed & (ENTER | PHOTO | MENU | AIM) != 0 {
                        self.return_help_to_page_select();
                    }
                }
            }
            _ => {}
        }
        self.help_timer = self.help_timer.wrapping_add(1);
    }

    fn title_texture_id(&self, index: usize) -> Option<TexId> {
        let loaded = self.title_loaded?;
        self.world.anm.loaded(loaded)?.textures.get(index).copied()
    }

    fn set_title_texture(&mut self, index: usize, width: u32, height: u32, rgba: Vec<u8>) {
        let Some(texture) = self.title_texture_id(index) else {
            return;
        };
        self.recorder.set_texture(
            texture,
            TextureData {
                width,
                height,
                rgba: rgba.into(),
                label: Some(format!("title_texture_{index}")),
            },
        );
    }

    fn source_anm_texture(&self, name: &str) -> Option<(u32, u32, Vec<u8>)> {
        let raw = self.source.read(name)?;
        let anm = AnmFile::parse(raw).ok()?;
        let mut textures = anm.textures().ok()?;
        let texture = textures.drain(..).flatten().next()?;
        Some((texture.width, texture.height, texture.rgba))
    }

    fn set_title_sprite(&mut self, script: i32, sprite: i32) {
        let id = self.title_vm(script);
        if id != 0 {
            let _ = self.world.anm.set_vm_sprite_by_id(id, sprite);
        }
    }

    fn scene_group_len(&self, group: usize) -> usize {
        scene_groups()
            .get(group)
            .map_or(0, |scenes| scenes.len())
    }

    fn create_scene_group_label_vm(&mut self) {
        let group = self.scene_group_cursor;
        self.create_title_vm(SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER, TITLE_DRAW_LAYER_FULL);
        if group <= SCENE_EXTRA_GROUP {
            self.create_title_vm(SCENE_SELECT_SCRIPT_LEVEL_LABEL, TITLE_DRAW_LAYER_FULL);
            self.set_title_sprite(
                SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER,
                group as i32 + SCENE_SELECT_SPRITE_LARGE_LEVEL_ONE,
            );
        } else {
            self.create_title_vm(
                SCENE_SELECT_SCRIPT_SPECIAL_EDITION_LABEL,
                TITLE_DRAW_LAYER_FULL,
            );
            self.set_title_sprite(
                SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER,
                group as i32
                    + (SCENE_SELECT_SPRITE_LARGE_LEVEL_ONE - (SCENE_EXTRA_GROUP as i32 + 1)),
            );
        }
    }

    fn create_scene_rows_for_group(&mut self, slide_direction: Option<i32>) {
        let group = self.scene_group_cursor;
        let scenes = scene_groups()[group];
        let unlocked = self.world.save_data.is_scene_group_unlocked(group);
        for (index, scene) in scenes.iter().enumerate().take(SCENE_ROW_COUNT) {
            let row_base = SCENE_ROW_CAPTION_FIRST + index as i32 * SCENE_ROW_SCRIPT_STRIDE;
            for offset in 0..3 {
                let script = row_base + offset;
                let id = self.create_title_vm(script, TITLE_DRAW_LAYER_FULL);
                if let Some(direction) = slide_direction {
                    let interrupt = if direction > 0 {
                        SCENE_ROW_SLIDE_IN_FROM_RIGHT
                    } else {
                        SCENE_ROW_SLIDE_IN_FROM_LEFT
                    };
                    self.world.anm.set_pending_interrupt(id, interrupt);
                }
            }
            let has_score = self
                .world
                .save_data
                .score_entries
                .get(scene.score_entry_index)
                .is_some_and(|entry| entry.score != 0);
            self.set_title_draw_enabled(row_base + 2, has_score);
            if !unlocked {
                self.set_title_draw_enabled(row_base, false);
                self.set_title_draw_enabled(row_base + 1, false);
                self.set_title_draw_enabled(row_base + 2, false);
            }
        }
    }

    fn update_scene_row_selection(&mut self) {
        let group = self.scene_group_cursor;
        let selected = self.scene_cursors[group];
        for index in 0..self.scene_group_len(group).min(SCENE_ROW_COUNT) {
            let interrupt = if index == selected {
                SCENE_ROW_HIGHLIGHT
            } else {
                SCENE_ROW_DIM
            };
            let row_base = SCENE_ROW_CAPTION_FIRST + index as i32 * SCENE_ROW_SCRIPT_STRIDE;
            for offset in 0..3 {
                self.set_title_interrupt(row_base + offset, interrupt);
            }
        }
    }

    fn update_scene_arrow_visibility(&mut self) {
        let group = self.scene_group_cursor;
        self.set_title_draw_enabled(
            SCENE_SELECT_SCRIPT_PREVIOUS_LEVEL_ARROW,
            group != 0,
        );
        self.set_title_draw_enabled(
            SCENE_SELECT_SCRIPT_NEXT_LEVEL_ARROW,
            group != self.scene_group_count.saturating_sub(1),
        );
    }

    fn update_scene_level_sprites(&mut self) {
        let group = self.scene_group_cursor;
        let level = if group > SCENE_EXTRA_GROUP {
            group - (SCENE_EXTRA_GROUP + 1)
        } else {
            group
        };
        self.set_title_sprite(
            SCENE_DETAIL_SCRIPT_LEVEL_NUMBER,
            level as i32 + SCENE_DETAIL_SPRITE_ORANGE_ONE,
        );
        self.set_title_sprite(
            SCENE_DETAIL_SCRIPT_SCENE_NUMBER,
            self.scene_cursors[group] as i32 + SCENE_DETAIL_SPRITE_ORANGE_ONE,
        );
    }

    fn reveal_scene_selection_number(&mut self) {
        self.set_title_interrupt(
            SCENE_DETAIL_SCRIPT_LEVEL_NUMBER,
            SCENE_DETAIL_INTERRUPT_REVEAL_SELECTION_NUMBER,
        );
        self.set_title_interrupt(
            SCENE_DETAIL_SCRIPT_LEVEL_SCENE_DASH,
            SCENE_DETAIL_INTERRUPT_REVEAL_SELECTION_NUMBER,
        );
        self.set_title_interrupt(
            SCENE_DETAIL_SCRIPT_SCENE_NUMBER,
            SCENE_DETAIL_INTERRUPT_REVEAL_SELECTION_NUMBER,
        );
    }

    fn tint_scene_background(&mut self, initial: bool) {
        let group = self.scene_group_cursor;
        let unlocked = self.world.save_data.is_scene_group_unlocked(group);
        let color = if unlocked {
            SCENE_GROUP_COLORS[group]
        } else if initial {
            SCENE_LOCKED_INITIAL_COLOR
        } else {
            SCENE_GROUP_COLORS[SCENE_GROUP_COUNT - 1]
        };
        let id = self.title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT);
        if id != 0 {
            let _ = self.world.anm.set_vm_color1_interpolation(
                id,
                SCENE_GROUP_TINT_FRAMES,
                0,
                color,
            );
        }
    }

    fn load_scene_mission_card(&mut self, group: usize, scene: usize, unlocked: bool) {
        let mut canvas = vec![0u8; 256 * 64 * 4];
        if unlocked
            && let Some(def) = scene_def(group, scene).copied()
        {
            if let Some((w, h, src)) = self.source_anm_texture(&format!(
                "mission{:03}.anm",
                def.group_preview_asset_selector
            )) {
                blit_rgba_rgba(&mut canvas, 256, 64, &src, w as usize, h as usize, 0, 0);
            }
            if let Some((w, h, src)) = self.source_anm_texture(&format!(
                "mission{:03}.anm",
                i32::from(def.scene_preview_asset_selector) + 100
            )) {
                blit_rgba_rgba(&mut canvas, 256, 64, &src, w as usize, h as usize, 0, 32);
            }
        } else if let Some((w, h, src)) =
            self.source_anm_texture(&format!("mission_{:02}.anm", group + 1))
        {
            blit_rgba_rgba(&mut canvas, 256, 64, &src, w as usize, h as usize, 0, 0);
        }
        self.set_title_texture(2, 256, 64, canvas);
    }

    fn load_scene_face(&mut self, face_index: i8) {
        let mut portrait = vec![0u8; 256 * 256 * 4];
        let mut lower = vec![0u8; 256 * 64 * 4];
        if face_index >= 0 {
            if let Some((w, h, src)) =
                self.source_anm_texture(&format!("fc{:02}.anm", face_index))
            {
                blit_rgba_rgba(&mut portrait, 256, 256, &src, w as usize, h as usize, 0, 0);
            }
            if let Some((w, h, src)) =
                self.source_anm_texture(&format!("fc{:02}b.anm", face_index))
            {
                blit_rgba_rgba(&mut lower, 256, 64, &src, w as usize, h as usize, 0, 0);
            }
        }
        self.set_title_texture(3, 256, 256, portrait);
        self.set_title_texture(4, 256, 64, lower);
    }

    fn refresh_scene_selection(&mut self) {
        let group = self.scene_group_cursor;
        let scene = self.scene_cursors[group];
        let Some(def) = scene_def(group, scene).copied() else {
            return;
        };
        let score_index = def.score_entry_index;
        self.selected_score_entry_index = score_index;
        let unlocked = self.world.save_data.is_scene_group_unlocked(group);

        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT,
            SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT_DISMISS,
        );
        self.scene_preview_timer = 0;

        let best_path = if group != SCENE_EXTRA_GROUP {
            format!("bestshot/bs_{:02}_{}.dat", group + 1, scene + 1)
        } else {
            format!("bestshot/bs_ex_{}.dat", scene + 1)
        };
        let best_bytes = self
            .save_dir
            .as_deref()
            .and_then(|dir| std::fs::read(crate::sources::find_file(dir, &best_path)).ok());
        let loaded = self.world.save_data.load_best_shot_for_scene(
            group,
            scene,
            best_bytes.as_deref(),
        );
        let preview_loaded =
            loaded && self.world.save_data.best_shot_records[score_index].components_loaded != 0;
        if preview_loaded {
            let (w, h, comment) = {
                let rec = &self.world.save_data.best_shot_records[score_index];
                (rec.width as f32, rec.height as f32, rec.comment.clone())
            };
            let preview = self.world.save_data.scene_preview_rgba(score_index);
            let mut canvas = vec![0u8; 256 * 256 * 4];
            for y in 0..192usize {
                let src = y * 256 * 4;
                let dst = y * 256 * 4;
                canvas[dst..dst + 256 * 4].copy_from_slice(&preview[src..src + 256 * 4]);
            }
            self.set_title_texture(1, 256, 256, canvas);
            let preview_id = self.title_vm(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE);
            if let Some(vm) = self.world.anm.get_vm_mut(preview_id) {
                if let Some(sprite) = vm.loaded_sprite.as_mut() {
                    sprite.u_end = w / 256.0;
                    sprite.v_end = h / 256.0;
                }
                vm.sprite_width = w;
                vm.sprite_height = h;
            }
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, true);
            let end = comment.iter().position(|&b| b == 0).unwrap_or(comment.len());
            let comment_text = crate::formats::sjis::decode(&comment[..end]);
            let id = self.create_title_vm(
                SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT,
                TITLE_DRAW_LAYER_FULL,
            );
            self.world
                .anm
                .set_vm_text_by_id(id, SCENE_COMMENT_TEXT_COLOR, &comment_text, 0);
            self.set_title_interrupt(
                SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE,
                SCENE_SELECT_BEST_SHOT_REVEAL_PREVIEW,
            );
        } else {
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, false);
        }

        self.load_scene_mission_card(group, scene, unlocked);
        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_MISSION_CARD,
            SCENE_SELECT_HIDE_STALE_ASSET,
        );
        self.set_title_interrupt(SCENE_SELECT_SCRIPT_MISSION_CARD, SCENE_SELECT_REVEAL_ASSET);

        let requirement = self.mission.score_requirement(group, scene);
        let score_record = self.world.save_data.score_entries[score_index];
        let face_index = if !unlocked {
            self.mission.special_face_asset_index(0)
        } else if score_record.score == 0 {
            if score_record.capture_time == 0 {
                self.mission.special_face_asset_index(1)
            } else {
                self.mission.special_face_asset_index(3)
            }
        } else if score_record.score < requirement {
            self.mission.special_face_asset_index(2)
        } else {
            self.mission.face_asset_index(group, scene)
        };
        if i32::from(face_index) != self.scene_last_queued_face {
            self.scene_last_queued_face = i32::from(face_index);
            self.load_scene_face(face_index);
            self.set_title_interrupt(
                SCENE_SELECT_SCRIPT_PORTRAIT,
                SCENE_SELECT_HIDE_STALE_ASSET,
            );
            self.set_title_interrupt(
                SCENE_SELECT_SCRIPT_PORTRAIT_LOWER,
                SCENE_SELECT_HIDE_STALE_ASSET,
            );
            self.set_title_interrupt(SCENE_SELECT_SCRIPT_PORTRAIT, SCENE_SELECT_REVEAL_ASSET);
            self.set_title_interrupt(
                SCENE_SELECT_SCRIPT_PORTRAIT_LOWER,
                SCENE_SELECT_REVEAL_ASSET,
            );
        }
    }

    fn set_scene_detail_sprite(&mut self, script: i32, sprite: i32) {
        self.set_title_sprite(script, sprite);
    }

    fn update_selected_scene_details(&mut self) {
        let index = self.selected_score_entry_index;
        let entry = self
            .world
            .save_data
            .score_entries
            .get(index)
            .copied()
            .unwrap_or_default();
        if entry.capture_time == 0 {
            for script in [
                SCENE_DETAIL_SCRIPT_MONTH_TENS,
                77,
                79,
                80,
                81,
                82,
                84,
                85,
                86,
                87,
                88,
                89,
                90,
                91,
            ] {
                self.set_scene_detail_sprite(script, SCENE_DETAIL_SPRITE_ORANGE_DASH);
            }
        } else {
            let parts = timestamp_parts(entry.capture_time);
            let parts = parts.unwrap_or((1, 1, 0, 0));
            let (month, day, hour, minute) = parts;
            let digit_scripts = [76, 77, 79, 80, 81, 82, 84, 85];
            let digits = [
                month / 10,
                month % 10,
                day / 10,
                day % 10,
                hour / 10,
                hour % 10,
                minute / 10,
                minute % 10,
            ];
            for (script, digit) in digit_scripts.iter().zip(digits.iter()) {
                self.set_scene_detail_sprite(
                    *script,
                    SCENE_DETAIL_SPRITE_ORANGE_ZERO + *digit,
                );
            }
            let value = entry.score_breakdown.final_score;
            for (position, divisor) in [100_000, 10_000, 1_000, 100, 10, 1]
                .iter()
                .enumerate()
            {
                self.set_scene_detail_sprite(
                    86 + position as i32,
                    SCENE_DETAIL_SPRITE_ORANGE_ZERO + (value / divisor) % 10,
                );
            }
        }
        let attempts = entry.attempt_count;
        for (script, divisor) in [
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_100000, 100_000u32),
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_10000, 10_000),
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_1000, 1_000),
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_100, 100),
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_10, 10),
            (SCENE_DETAIL_SCRIPT_ATTEMPTS_1, 1),
        ] {
            if attempts / divisor != 0 || divisor == 1 {
                self.set_scene_detail_sprite(
                    script,
                    SCENE_DETAIL_SPRITE_GREEN_ZERO + (attempts / divisor % 10) as i32,
                );
                self.set_title_draw_enabled(script, true);
            } else {
                self.set_title_draw_enabled(script, false);
            }
        }
    }

    fn scene_preview_line(&self, column: usize) -> (u32, String) {
        let group = self.scene_group_cursor;
        let scene = self.scene_cursors[group];
        let unlocked = self.world.save_data.is_scene_group_unlocked(group);
        if !unlocked {
            let text = resolve_scene_text(
                self.mission.special_encoded_text(0),
                column,
                SCENE_TEXT_MESSAGE_GROUP,
                0,
            );
            return (SCENE_PREVIEW_NOTE_COLOR, text);
        }
        let Some(def) = scene_def(group, scene) else {
            return (SCENE_PREVIEW_NOTE_COLOR, String::new());
        };
        let entry = &self.world.save_data.score_entries[def.score_entry_index];
        let requirement = self.mission.score_requirement(group, scene);
        if entry.score == 0 {
            let (slot, key_scene) = if entry.capture_time == 0 {
                (1usize, 1usize)
            } else {
                (3usize, 3usize)
            };
            let text = resolve_scene_text(
                self.mission.special_encoded_text(slot),
                column,
                SCENE_TEXT_MESSAGE_GROUP,
                key_scene,
            );
            return (SCENE_PREVIEW_NOTE_COLOR, text);
        }
        if entry.score < requirement {
            let text = resolve_scene_text(
                self.mission.special_encoded_text(2),
                column,
                SCENE_TEXT_MESSAGE_GROUP,
                2,
            );
            return (SCENE_PREVIEW_NOTE_COLOR, text);
        }
        let encoded = self.mission.encoded_text(group, scene);
        if encoded.is_empty() {
            return (SCENE_PREVIEW_TITLE_COLOR, " ".to_owned());
        }
        let text = resolve_scene_text(encoded, column, group, scene);
        (SCENE_PREVIEW_TITLE_COLOR, text)
    }

    fn create_scene_preview_text_vm(&mut self, slot: usize, script: i32, column: usize) {
        let Some(text_loaded) = self.world.text_anm else {
            return;
        };
        let id = self
            .world
            .anm
            .create_vm_variant0(text_loaded, script, TITLE_DRAW_LAYER_FULL);
        self.scene_preview_text_vms[slot] = id;
        let (color, text) = self.scene_preview_line(column);
        if let Some(vm) = self.world.anm.get_vm_mut(id) {
            vm.glyph_width = SCENE_PREVIEW_GLYPH_SIZE;
            vm.glyph_height = SCENE_PREVIEW_GLYPH_SIZE;
        }
        self.world.anm.set_vm_text_by_id(id, color, &text, 1);
    }

    fn build_scene_preview_text(&mut self) {
        match self.scene_preview_timer {
            0 => {
                for slot in 0..3usize {
                    let id = self.scene_preview_text_vms[slot];
                    if id != 0 {
                        self.world.anm.set_pending_interrupt(id, 1);
                    }
                }
            }
            SCENE_PREVIEW_FIRST_LINE_FRAME => {
                self.create_scene_preview_text_vm(0, SCENE_SELECT_TEXT_SCRIPT_PREVIEW_TOP, 0);
            }
            value if value == SCENE_PREVIEW_FIRST_LINE_FRAME + SCENE_PREVIEW_LINE_INTERVAL => {
                self.create_scene_preview_text_vm(1, SCENE_SELECT_TEXT_SCRIPT_PREVIEW_MIDDLE, 1);
            }
            value
                if value
                    == SCENE_PREVIEW_FIRST_LINE_FRAME + SCENE_PREVIEW_LINE_INTERVAL * 2 =>
            {
                self.create_scene_preview_text_vm(2, SCENE_SELECT_TEXT_SCRIPT_PREVIEW_BOTTOM, 2);
            }
            _ => {}
        }
        self.scene_preview_timer = self.scene_preview_timer.wrapping_add(1);
    }

    fn create_scene_select_common_vms(&mut self) {
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_ENTER_SUBMENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_DIM_IN_SUBMENU);
        self.create_title_vm(SCENE_SELECT_SCRIPT_HEADING, TITLE_DRAW_LAYER_FULL);
        self.create_scene_group_label_vm();
        self.create_title_vm(SCENE_SELECT_SCRIPT_PREVIOUS_LEVEL_ARROW, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_NEXT_LEVEL_ARROW, TITLE_DRAW_LAYER_FULL);
        self.update_scene_arrow_visibility();
        self.create_title_vm(SCENE_SELECT_SCRIPT_BEST_SHOT_CAPTION, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_SCORE_CAPTION, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_PORTRAIT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_PORTRAIT_LOWER, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_DETAILS_BACKDROP, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_CONTROLS_HINT, TITLE_DRAW_LAYER_FULL);
    }

    fn create_scene_detail_vms(&mut self) {
        self.create_title_vm(SCENE_DETAIL_SCRIPT_LEVEL_NUMBER, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_LEVEL_SCENE_DASH, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_SCENE_NUMBER, TITLE_DRAW_LAYER_FULL);
        for offset in 0..SCENE_DETAIL_CAPTURE_STRIP_COUNT {
            self.create_title_vm(
                SCENE_DETAIL_SCRIPT_MONTH_TENS + offset as i32,
                TITLE_DRAW_LAYER_FULL,
            );
        }
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_CAPTION, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_UNIT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_100000, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_10000, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_1000, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_100, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_10, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_DETAIL_SCRIPT_ATTEMPTS_1, TITLE_DRAW_LAYER_FULL);
    }

    fn enter_scene_select(&mut self) {
        self.saved_title_selection = self.menu_selection;
        if self.title_loaded.is_none() {
            self.setup_submenu_title_anm();
            self.screen = Screen::SceneSelect;
            self.menu_selection = 0;
            let group = self.menu_group.min(SCENE_GROUP_COUNT - 1);
            let max_scene = scene_groups()[group].len().saturating_sub(1);
            self.menu_scene = self.menu_scene.min(max_scene);
            return;
        }
        self.close_title_main_menu();
        let highest = self.world.save_data.find_highest_unlocked_scene_group();
        self.scene_group_count = if highest < SCENE_SELECT_FIRST_PAGE_GROUPS - 1 {
            SCENE_SELECT_FIRST_PAGE_GROUPS
        } else if highest < SCENE_SELECT_SECOND_PAGE_GROUPS - 1 {
            SCENE_SELECT_SECOND_PAGE_GROUPS
        } else {
            (highest + 2).min(SCENE_GROUP_COUNT)
        };
        let saved_group = self.world.save_data.profile.last_selected_group.max(0) as usize;
        self.scene_group_cursor = saved_group.min(self.scene_group_count - 1);
        self.scene_cursors = [0; SCENE_GROUP_COUNT];
        let saved_scene = self.world.save_data.profile.last_selected_scene.max(0) as usize;
        let current_len = self.scene_group_len(self.scene_group_cursor);
        if current_len > 0 {
            self.scene_cursors[self.scene_group_cursor] = saved_scene.min(current_len - 1);
        }
        self.selected_score_entry_index = scene_groups()[self.scene_group_cursor]
            [self.scene_cursors[self.scene_group_cursor]]
            .score_entry_index;
        self.scene_last_queued_face = -1;
        self.scene_preview_timer = 0;
        self.scene_preview_text_vms = [0; 3];
        self.scene_show_rates = false;
        self.scene_details_visible = true;

        self.create_scene_select_common_vms();
        self.create_scene_rows_for_group(None);
        self.create_title_vm(SCENE_SELECT_SCRIPT_BEST_SHOT_SHADE, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(SCENE_SELECT_SCRIPT_MISSION_CARD, TITLE_DRAW_LAYER_FULL);
        self.create_scene_detail_vms();
        self.update_scene_level_sprites();
        self.reveal_scene_selection_number();
        self.update_selected_scene_details();
        self.tint_scene_background(true);
        self.menu_group = self.scene_group_cursor;
        self.menu_scene = self.scene_cursors[self.scene_group_cursor];
        self.menu_selection = 0;
        self.screen = Screen::SceneSelect;
    }

    fn exit_scene_select(&mut self) {
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_LEFT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.set_title_interrupt(TITLE_SCRIPT_SUBMENU_BG_RIGHT, TITLE_ANM_BACKGROUND_FADE_OUT);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_LEFT, TITLE_DRAW_LAYER_FULL);
        self.create_title_vm(TITLE_SCRIPT_MAIN_BG_RIGHT, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(TITLE_SCRIPT_LOGO, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_SUBTITLE, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_version_interrupt(TITLE_VERSION_ANM_RESTORE_MAIN_MENU);
        self.set_title_interrupt(TITLE_SCRIPT_COPYRIGHT, TITLE_ANM_LOGO_RESTORE_MAIN_MENU);
        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_HEADING,
            SCENE_SELECT_SCRIPT_HEADING_DISMISS,
        );
        for script in [
            SCENE_SELECT_SCRIPT_PREVIOUS_LEVEL_ARROW,
            SCENE_SELECT_SCRIPT_NEXT_LEVEL_ARROW,
            SCENE_SELECT_SCRIPT_LEVEL_LABEL,
            SCENE_SELECT_SCRIPT_SPECIAL_EDITION_LABEL,
            SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER,
            SCENE_SELECT_SCRIPT_BEST_SHOT_CAPTION,
            SCENE_SELECT_SCRIPT_CONTROLS_HINT,
        ] {
            self.set_title_interrupt(script, SCENE_SELECT_SCRIPT_HEADING_DISMISS);
        }
        for script in [
            SCENE_SELECT_SCRIPT_PORTRAIT,
            SCENE_SELECT_SCRIPT_PORTRAIT_LOWER,
            SCENE_SELECT_SCRIPT_DETAILS_BACKDROP,
            SCENE_SELECT_SCRIPT_MISSION_CARD,
        ] {
            self.set_title_interrupt(script, SCENE_SELECT_DETAIL_DISMISS);
        }
        for scene in 0..SCENE_ROW_COUNT {
            let base = SCENE_ROW_CAPTION_FIRST + scene as i32 * SCENE_ROW_SCRIPT_STRIDE;
            for offset in 0..3 {
                self.set_title_interrupt(base + offset, SCENE_ROW_DISMISS);
            }
        }
        for script in [
            SCENE_SELECT_SCRIPT_BEST_SHOT_SHADE,
            SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE,
        ] {
            self.set_title_interrupt(script, SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE_DISMISS);
        }
        for script in [
            SCENE_DETAIL_SCRIPT_SCORE_CAPTION,
            SCENE_DETAIL_SCRIPT_LEVEL_NUMBER,
            SCENE_DETAIL_SCRIPT_LEVEL_SCENE_DASH,
            SCENE_DETAIL_SCRIPT_SCENE_NUMBER,
        ] {
            self.set_title_interrupt(script, SCENE_SELECT_DETAIL_DISMISS);
        }
        for offset in 0..SCENE_DETAIL_CAPTURE_STRIP_COUNT {
            self.set_title_interrupt(
                SCENE_DETAIL_SCRIPT_MONTH_TENS + offset as i32,
                SCENE_SELECT_DETAIL_DISMISS,
            );
        }
        for script in [
            SCENE_DETAIL_SCRIPT_ATTEMPTS_CAPTION,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_UNIT,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_100000,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_10000,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_1000,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_100,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_10,
            SCENE_DETAIL_SCRIPT_ATTEMPTS_1,
        ] {
            self.set_title_interrupt(script, SCENE_SELECT_DETAIL_DISMISS);
        }
        for slot in 0..3usize {
            let id = self.scene_preview_text_vms[slot];
            if id != 0 {
                self.world.anm.set_pending_interrupt(id, 1);
            }
            self.scene_preview_text_vms[slot] = 0;
        }
        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT,
            SCENE_SELECT_SCRIPT_BEST_SHOT_COMMENT_DISMISS,
        );
        self.create_title_menu_vms();
        self.menu_selection = self
            .saved_title_selection
            .min(TITLE_MENU_CHOICE_COUNT - 1);
        self.screen = Screen::Title;
    }

    fn on_scene_group_changed(&mut self, old_group: usize, direction: i32) {
        let group = self.scene_group_cursor;
        self.play_cue(SOUND_MOVE_MENU);
        for script in [
            SCENE_SELECT_SCRIPT_LEVEL_LABEL,
            SCENE_SELECT_SCRIPT_SPECIAL_EDITION_LABEL,
            SCENE_SELECT_SCRIPT_LARGE_LEVEL_NUMBER,
        ] {
            let id = self.title_vm(script);
            if id != 0 {
                self.world.anm.mark_for_deletion(id);
            }
        }
        self.create_scene_group_label_vm();
        self.selected_score_entry_index =
            scene_groups()[group][self.scene_cursors[group]].score_entry_index;
        let old_len = self.scene_group_len(old_group).min(SCENE_ROW_COUNT);
        for index in 0..old_len {
            let interrupt = if direction <= 0 {
                SCENE_ROW_SLIDE_OUT_RIGHT
            } else {
                SCENE_ROW_SLIDE_OUT_LEFT
            };
            let base = SCENE_ROW_CAPTION_FIRST + index as i32 * SCENE_ROW_SCRIPT_STRIDE;
            for offset in 0..3 {
                self.set_title_interrupt(base + offset, interrupt);
            }
        }
        self.create_scene_rows_for_group(Some(direction));
        let out_interrupt = if direction <= 0 {
            SCENE_SELECT_BEST_SHOT_SLIDE_OUT_RIGHT
        } else {
            SCENE_SELECT_BEST_SHOT_SLIDE_OUT_LEFT
        };
        self.set_title_interrupt(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, out_interrupt);
        self.create_title_vm(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, TITLE_DRAW_LAYER_FULL);
        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE,
            SCENE_SELECT_BEST_SHOT_RESET_TINT,
        );
        let in_interrupt = if direction > 0 {
            SCENE_SELECT_BEST_SHOT_SLIDE_IN_FROM_RIGHT
        } else {
            SCENE_SELECT_BEST_SHOT_SLIDE_IN_FROM_LEFT
        };
        self.set_title_interrupt(SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE, in_interrupt);
        self.set_title_interrupt(
            SCENE_SELECT_SCRIPT_MISSION_CARD,
            SCENE_SELECT_HIDE_STALE_ASSET,
        );
        self.screen_timer = SCENE_SELECT_GROUP_SWITCH_FRAME;
        self.update_scene_level_sprites();
        self.reveal_scene_selection_number();
        self.update_selected_scene_details();
        self.world.save_data.profile.last_selected_group = group as i16;
        self.world.save_data.profile.last_selected_scene =
            self.scene_cursors[group] as i16;
        self.update_scene_arrow_visibility();
        self.tint_scene_background(false);
        self.menu_group = group;
        self.menu_scene = self.scene_cursors[group];
    }

    fn start_selected_scene(&mut self) {
        let group = self.scene_group_cursor;
        let scene = self.scene_cursors[group];
        if let Some(index) = SCENE_DEFINITIONS
            .iter()
            .position(|def| def.group == group && def.scene == scene)
        {
            self.start_scene_index(index);
        }
    }

    fn step_scene_select(&mut self) {
        if self.title_loaded.is_none() {
            self.step_scene_select_fallback();
            return;
        }
        if self.screen_timer < SCENE_SELECT_OPEN_FRAMES {
            return;
        }
        if self.screen_timer == SCENE_SELECT_OPEN_FRAMES {
            self.update_scene_row_selection();
            self.refresh_scene_selection();
        }

        if self.input.pressed & KEY_S != 0 {
            self.scene_show_rates = !self.scene_show_rates;
        }
        if self.input.current & SKIP != 0 {
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_PORTRAIT, false);
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_PORTRAIT_LOWER, false);
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_DETAILS_BACKDROP, false);
            for slot in 0..3usize {
                let id = self.scene_preview_text_vms[slot];
                if id != 0 {
                    self.world
                        .anm
                        .set_vm_flag_by_id(id, F_DRAW_ENABLED, false);
                }
            }
            self.scene_details_visible = false;
        } else {
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_PORTRAIT, true);
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_PORTRAIT_LOWER, true);
            self.set_title_draw_enabled(SCENE_SELECT_SCRIPT_DETAILS_BACKDROP, true);
            for slot in 0..3usize {
                let id = self.scene_preview_text_vms[slot];
                if id != 0 {
                    self.world
                        .anm
                        .set_vm_flag_by_id(id, F_DRAW_ENABLED, true);
                }
            }
            self.scene_details_visible = true;
        }

        let score_index = self.selected_score_entry_index;
        if self.input.pressed & KEY_L != 0
            && self
                .world
                .save_data
                .score_entries
                .get(score_index)
                .is_some_and(|entry| entry.record_header.magic != 0)
        {
            self.world.save_data.score_entries[score_index]
                .flag_bits
                .0 ^= crate::formats::score::SceneScoreFlagBits::BEST_SHOT_LOCKED;
        }

        let old_group = self.scene_group_cursor;
        let mut direction = 0i32;
        if self.input.pressed & LEFT != 0 {
            direction = -1;
            self.scene_group_cursor = (old_group + self.scene_group_count - 1)
                % self.scene_group_count;
        }
        if self.input.pressed & RIGHT != 0 {
            direction = 1;
            self.scene_group_cursor =
                (old_group + 1) % self.scene_group_count;
        }
        if direction != 0 {
            self.on_scene_group_changed(old_group, direction);
        } else {
            let group = self.scene_group_cursor;
            if self.world.save_data.is_scene_group_unlocked(group) {
                let len = self.scene_group_len(group);
                let old_scene = self.scene_cursors[group];
                if self.menu_nav() & UP != 0 {
                    self.scene_cursors[group] = (old_scene + len - 1) % len;
                }
                if self.menu_nav() & DOWN != 0 {
                    self.scene_cursors[group] = (self.scene_cursors[group] + 1) % len;
                }
                if self.scene_cursors[group] != old_scene {
                    self.play_cue(SOUND_MOVE_MENU);
                    self.selected_score_entry_index =
                        scene_groups()[group][self.scene_cursors[group]].score_entry_index;
                    self.update_scene_row_selection();
                    self.refresh_scene_selection();
                    self.set_title_interrupt(
                        SCENE_SELECT_SCRIPT_BEST_SHOT_IMAGE,
                        SCENE_SELECT_BEST_SHOT_RESET_TINT,
                    );
                    self.set_title_interrupt(
                        SCENE_SELECT_SCRIPT_MISSION_CARD,
                        SCENE_SELECT_HIDE_STALE_ASSET,
                    );
                    self.update_scene_level_sprites();
                    self.reveal_scene_selection_number();
                    self.update_selected_scene_details();
                    self.world.save_data.profile.last_selected_scene =
                        self.scene_cursors[group] as i16;
                    self.menu_scene = self.scene_cursors[group];
                }
                if self.input.pressed & (ENTER | PHOTO) != 0 {
                    self.play_cue(SOUND_SELECT);
                    self.start_selected_scene();
                    return;
                }
            }
            if self.input.pressed & (MENU | AIM) != 0 {
                self.exit_scene_select();
                return;
            }
        }
        self.build_scene_preview_text();
    }

    fn step_scene_select_fallback(&mut self) {
        if self.menu_cancel() {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
            return;
        }
        let groups = scene_groups();
        if self.menu_nav() & LEFT != 0 {
            self.menu_group = (self.menu_group + SCENE_GROUP_COUNT - 1) % SCENE_GROUP_COUNT;
            self.menu_selection = 0;
        }
        if self.menu_nav() & RIGHT != 0 {
            self.menu_group = (self.menu_group + 1) % SCENE_GROUP_COUNT;
            self.menu_selection = 0;
        }
        let scenes = groups[self.menu_group];
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + scenes.len() - 1) % scenes.len();
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % scenes.len();
        }
        if self.menu_confirm() && self.menu_selection < scenes.len() {
            let scene = &scenes[self.menu_selection];
            if self.world.save_data.is_scene_group_unlocked(scene.group) {
                let index = SCENE_DEFINITIONS
                    .iter()
                    .position(|d| {
                        d.group == scene.group
                            && d.scene == scene.scene
                            && d.score_entry_index == scene.score_entry_index
                    })
                    .unwrap_or(scene.score_entry_index);
                self.start_scene_index(index);
            }
        }
    }

    fn step_options(&mut self) {
        if self.title_loaded.is_none() {
            self.step_options_fallback();
            return;
        }
        if self.screen_timer < OPTIONS_OPEN_FRAMES {
            return;
        }
        if self.screen_timer == OPTIONS_OPEN_FRAMES {
            self.update_options_selection_sprites();
        }

        let previous = self.menu_selection;
        if self.input.pressed & UP != 0 {
            self.menu_selection =
                (self.menu_selection + OPTIONS_ROW_COUNT - 1) % OPTIONS_ROW_COUNT;
        }
        if self.input.pressed & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % OPTIONS_ROW_COUNT;
        }
        if previous != self.menu_selection {
            self.play_cue(SOUND_MOVE_MENU);
            self.update_options_selection_sprites();
        } else {
            let left = self.menu_nav() & LEFT != 0;
            let right = self.menu_nav() & RIGHT != 0;
            if left || right {
                if left {
                    match self.menu_selection {
                        3 => {
                            self.cfg.windowed = 1 - self.cfg.windowed;
                            self.update_options_window_mode_sprites();
                        }
                        4 => {
                            let v = i32::from(self.cfg.music_volume);
                            self.cfg.music_volume = (v - OPTIONS_VOLUME_STEP).clamp(0, 100) as i8;
                            self.update_options_volume_sprites(true, i32::from(self.cfg.music_volume));
                        }
                        5 => {
                            let v = i32::from(self.cfg.sfx_volume);
                            self.cfg.sfx_volume = (v - OPTIONS_VOLUME_STEP).clamp(0, 100) as i8;
                            self.update_options_volume_sprites(false, i32::from(self.cfg.sfx_volume));
                        }
                        _ => {}
                    }
                }
                if right {
                    match self.menu_selection {
                        3 => {
                            self.cfg.windowed = 1 - self.cfg.windowed;
                            self.update_options_window_mode_sprites();
                        }
                        4 => {
                            let v = i32::from(self.cfg.music_volume);
                            self.cfg.music_volume = (v + OPTIONS_VOLUME_STEP).clamp(0, 100) as i8;
                            self.update_options_volume_sprites(true, i32::from(self.cfg.music_volume));
                        }
                        5 => {
                            let v = i32::from(self.cfg.sfx_volume);
                            self.cfg.sfx_volume = (v + OPTIONS_VOLUME_STEP).clamp(0, 100) as i8;
                            self.update_options_volume_sprites(false, i32::from(self.cfg.sfx_volume));
                        }
                        _ => {}
                    }
                }
            }

            self.audio.set_bgm_volume(i32::from(self.cfg.music_volume));
            self.audio.set_sfx_volume(i32::from(self.cfg.sfx_volume));
            if self.menu_selection == 5
                && self
                    .ui_timer
                    .is_multiple_of(OPTIONS_SFX_PREVIEW_FRAMES)
            {
                self.play_cue(SOUND_TAKE_PHOTO);
            }

            let joystick_button = if self.pad.buttons != 0 {
                self.pad.buttons.trailing_zeros() as i16
            } else {
                OPTIONS_JOYSTICK_BUTTON_COUNT
            };
            if joystick_button < OPTIONS_JOYSTICK_BUTTON_COUNT
                && self.options_last_pad_button != joystick_button
            {
                match self.menu_selection {
                    0 => {
                        self.play_cue(SOUND_SELECT);
                        let b = &mut self.options_binding;
                        if b.menu_button == joystick_button {
                            b.menu_button = b.photo_button;
                        }
                        if b.aim_button == joystick_button {
                            b.aim_button = b.photo_button;
                        }
                        b.photo_button = joystick_button;
                        self.update_options_binding_sprites();
                    }
                    1 => {
                        self.play_cue(SOUND_SELECT);
                        let b = &mut self.options_binding;
                        if b.menu_button == joystick_button {
                            b.menu_button = b.aim_button;
                        }
                        if b.photo_button == joystick_button {
                            b.photo_button = b.aim_button;
                        }
                        b.aim_button = joystick_button;
                        self.update_options_binding_sprites();
                    }
                    2 => {
                        self.play_cue(SOUND_SELECT);
                        let b = &mut self.options_binding;
                        if b.aim_button == joystick_button {
                            b.aim_button = b.menu_button;
                        }
                        if b.photo_button == joystick_button {
                            b.photo_button = b.menu_button;
                        }
                        b.menu_button = joystick_button;
                        self.update_options_binding_sprites();
                    }
                    _ => {}
                }
            }
            self.options_last_pad_button = joystick_button;

            if self.menu_confirm() {
                if self.menu_selection == 6 {
                    self.play_cue(SOUND_BACK);
                    self.finish_options_menu();
                }
                return;
            }
            if self.menu_cancel() {
                self.play_cue(SOUND_BACK);
                if self.menu_selection == 6 {
                    self.finish_options_menu();
                }
            }
        }
    }

    fn step_options_fallback(&mut self) {
        let items = 3;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + items - 1) % items;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % items;
        }
        let delta = if self.menu_nav() & LEFT != 0 {
            -5
        } else if self.menu_nav() & RIGHT != 0 {
            5
        } else {
            0
        };
        if delta != 0 {
            if self.menu_selection == 0 {
                let v = (i32::from(self.cfg.music_volume) + delta).clamp(0, 100);
                self.cfg.music_volume = v as i8;
                self.audio.set_bgm_volume(v);
            } else if self.menu_selection == 1 {
                let v = (i32::from(self.cfg.sfx_volume) + delta).clamp(0, 100);
                self.cfg.sfx_volume = v as i8;
                self.audio.set_sfx_volume(v);
            }
        }
        if self.menu_cancel() || (self.menu_confirm() && self.menu_selection == 2) {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
        }
    }

    fn step_paused(&mut self) {
        if self.result_kind != 1 || self.pause_loaded.is_none() {
            self.step_paused_fallback();
            return;
        }
        if self.step_result_exit() {
            return;
        }
        if self.screen_timer < RESULT_MENU_INPUT_DELAY_FRAMES {
            return;
        }
        if self.screen_timer == RESULT_MENU_INPUT_DELAY_FRAMES {
            self.update_result_selection(self.result_menu_first, self.result_menu_count, self.menu_selection);
        }
        if self.menu_nav() & UP != 0 {
            self.move_result_cursor(-1);
        }
        if self.menu_nav() & DOWN != 0 {
            self.move_result_cursor(1);
        }
        if self.menu_cancel() {
            self.play_cue(SOUND_BACK);
            self.menu_selection = 0;
            self.fade_all_result_menu();
            self.begin_result_exit(RESULT_EXIT_PAUSE_RESUME);
            return;
        }
        if self.menu_confirm() {
            match self.menu_selection {
                0 => {
                    self.play_cue(SOUND_BACK);
                    self.fade_all_result_menu();
                    self.begin_result_exit(RESULT_EXIT_PAUSE_RESUME);
                }
                1 => {
                    self.play_cue(SOUND_SELECT);
                    self.begin_result_exit(RESULT_EXIT_RETRY);
                }
                2 => {
                    self.play_cue(SOUND_SELECT);
                    self.begin_result_exit(RESULT_EXIT_TITLE);
                }
                _ => {}
            }
        }
    }

    fn step_paused_fallback(&mut self) {
        let items = 4;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + items - 1) % items;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % items;
        }
        if self.menu_cancel() || (self.menu_confirm() && self.menu_selection == 0) {
            crate::core::timer::set_anm_game_speed(self.saved_game_speed);
            self.screen = Screen::Playing;
            return;
        }
        if self.menu_confirm() {
            match self.menu_selection {
                1 => self.retry_scene(),
                2 => self.return_to_scene_select(),
                3 => self.return_to_title(),
                _ => {}
            }
        }
    }

    fn recreate_result_menu_vms(&mut self) {
        let kind = self.result_return_kind;
        if self.result_photo_vm != 0 {
            self.world.anm.mark_for_deletion(self.result_photo_vm);
            self.result_photo_vm = 0;
        }
        if self.result_photo_transition_vm != 0 {
            self.world
                .anm
                .mark_for_deletion(self.result_photo_transition_vm);
            self.result_photo_transition_vm = 0;
        }
        if kind == 2 {
            self.create_result_vm(RESULT_VM_FAILED_TITLE, PAUSE_SCRIPT_FAILED_TITLE);
            self.create_result_vm(RESULT_VM_FAILED_RETRY, PAUSE_SCRIPT_FAILED_RETRY);
            self.create_result_vm(RESULT_VM_FAILED_QUIT, PAUSE_SCRIPT_FAILED_QUIT);
            self.create_result_vm(
                RESULT_VM_FAILED_SAVE_REPLAY,
                PAUSE_SCRIPT_FAILED_SAVE_REPLAY,
            );
            self.result_kind = 2;
            self.result_menu_first = RESULT_VM_FAILED_RETRY;
            self.result_menu_count = 3;
        } else {
            self.create_result_vm(RESULT_VM_SUCCESS_TITLE, PAUSE_SCRIPT_SUCCESS_TITLE);
            self.create_result_vm(RESULT_VM_SUCCESS_RETRY, PAUSE_SCRIPT_SUCCESS_RETRY);
            self.create_result_vm(
                RESULT_VM_SUCCESS_NEXT_SCENE,
                PAUSE_SCRIPT_SUCCESS_NEXT_SCENE,
            );
            self.create_result_vm(RESULT_VM_SUCCESS_RETURN, PAUSE_SCRIPT_SUCCESS_RETURN);
            self.create_result_vm(
                RESULT_VM_SUCCESS_SAVE_REPLAY,
                PAUSE_SCRIPT_SUCCESS_SAVE_REPLAY,
            );
            if self.result_next_disabled {
                let id = self.result_vms[RESULT_VM_SUCCESS_NEXT_SCENE];
                if let Some(vm) = self.world.anm.get_vm_mut(id) {
                    vm.primary_color =
                        crate::core::types::Color::from_argb(RESULT_DISABLED_ITEM_COLOR);
                }
            }
            self.result_kind = 3;
            self.result_menu_first = RESULT_VM_SUCCESS_RETRY;
            self.result_menu_count = 4;
            self.prepare_result_best_shot();
        }
        self.result_flow = 0;
        self.result_exit_action = RESULT_EXIT_NONE;
        self.menu_selection = self.result_return_selection;
        self.screen_timer = 0;
        self.refresh_result_anm_layers();
    }

    fn enter_replay_slot_select(&mut self) {
        self.result_return_kind = self.result_kind;
        self.result_return_selection = self.menu_selection;
        for index in 3..RESULT_VM_COUNT {
            let id = self.result_vms[index];
            if id != 0 {
                self.world.anm.mark_for_deletion(id);
            }
            self.result_vms[index] = 0;
        }
        self.refresh_replay_slots();
        self.result_flow = 1;
        self.result_exit_action = RESULT_EXIT_NONE;
        self.result_flow_timer = 0;
        self.menu_selection = 0;
        self.result_name_cursor = 0;
        let profile_name = self.world.save_data.profile.replay_name;
        self.result_replay_name = [b' '; 9];
        self.result_replay_name[..RESULT_NAME_LENGTH]
            .copy_from_slice(&profile_name[..RESULT_NAME_LENGTH]);
        self.result_replay_name[RESULT_NAME_LENGTH] = 0;
    }

    fn step_result_slot_select(&mut self) {
        let count = REPLAY_NUMBERED_SLOT_COUNT;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + count - 1) % count;
            self.play_cue(SOUND_MOVE_MENU);
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % count;
            self.play_cue(SOUND_MOVE_MENU);
        }
        if self.input.pressed & (ENTER | PHOTO) != 0 {
            self.play_cue(SOUND_SELECT);
            self.result_flow = 2;
            self.result_name_cursor = 0;
            self.result_flow_timer = 0;
            let all_spaces = self.result_replay_name[..RESULT_NAME_LENGTH]
                .iter()
                .all(|&b| b == b' ');
            self.result_keyboard_selection = if all_spaces { 0 } else { RESULT_KEY_END };
        } else if self.input.pressed & (MENU | AIM) != 0 {
            self.play_cue(SOUND_BACK);
            self.recreate_result_menu_vms();
        }
    }

    fn step_result_name_entry(&mut self) {
        if self.menu_nav() & UP != 0 {
            let mut sel = self.result_keyboard_selection;
            sel = if sel < RESULT_KEYBOARD_COLUMNS {
                sel + RESULT_KEY_COUNT - RESULT_KEYBOARD_COLUMNS
            } else {
                sel - RESULT_KEYBOARD_COLUMNS
            };
            self.result_keyboard_selection = sel;
        }
        if self.menu_nav() & DOWN != 0 {
            let mut sel = self.result_keyboard_selection + RESULT_KEYBOARD_COLUMNS;
            if sel >= RESULT_KEY_COUNT {
                sel -= RESULT_KEY_COUNT;
            }
            self.result_keyboard_selection = sel;
        }
        if self.menu_nav() & LEFT != 0 {
            let sel = self.result_keyboard_selection;
            self.result_keyboard_selection = if sel % RESULT_KEYBOARD_COLUMNS == 0 {
                sel + RESULT_KEYBOARD_COLUMNS - 1
            } else {
                sel - 1
            };
        }
        if self.menu_nav() & RIGHT != 0 {
            let sel = self.result_keyboard_selection + 1;
            self.result_keyboard_selection = if sel % RESULT_KEYBOARD_COLUMNS == 0 {
                sel - RESULT_KEYBOARD_COLUMNS
            } else {
                sel
            };
        }
        if self.input.pressed & (ENTER | PHOTO) != 0 {
            match self.result_keyboard_selection {
                RESULT_KEY_END => {
                    self.play_cue(SOUND_SELECT);
                    self.save_result_replay();
                    self.result_flow = 1;
                    self.result_flow_timer = 0;
                }
                RESULT_KEY_BACKSPACE => {
                    self.play_cue(SOUND_BACK);
                    if self.result_name_cursor == RESULT_NAME_LENGTH - 1
                        && self.result_replay_name[RESULT_NAME_LENGTH - 1] != b' '
                    {
                        self.result_replay_name[RESULT_NAME_LENGTH - 1] = b' ';
                    } else {
                        self.result_name_cursor = self.result_name_cursor.saturating_sub(1);
                        self.result_replay_name[self.result_name_cursor] = b' ';
                    }
                }
                RESULT_KEY_SPACE => {
                    self.play_cue(SOUND_SELECT);
                    self.result_replay_name[self.result_name_cursor] = b' ';
                    self.advance_result_name_cursor();
                }
                selected => {
                    self.play_cue(SOUND_SELECT);
                    self.result_replay_name[self.result_name_cursor] =
                        RESULT_ALPHABET[selected.min(RESULT_KEY_COUNT - 1)];
                    self.advance_result_name_cursor();
                }
            }
        }
        if self.input.pressed & (MENU | AIM) != 0 {
            self.play_cue(SOUND_BACK);
            if self.result_name_cursor > 0 {
                self.result_name_cursor -= 1;
                self.result_replay_name[self.result_name_cursor] = b' ';
            } else {
                self.result_flow = 1;
                self.result_flow_timer = 0;
            }
        }
    }

    fn advance_result_name_cursor(&mut self) {
        self.result_name_cursor += 1;
        if self.result_name_cursor >= RESULT_NAME_LENGTH {
            self.result_name_cursor = RESULT_NAME_LENGTH - 1;
            self.result_keyboard_selection = RESULT_KEY_END;
        }
    }

    fn set_result_photo_size(&mut self, id: u32, photo_index: i32) {
        let slot_size = self
            .world
            .stage
            .slots
            .get(photo_index.max(0) as usize)
            .map(|slot| (slot.width as f32, slot.height as f32))
            .filter(|&(w, h)| w > 0.0 && h > 0.0);
        let captured_size = self
            .world
            .stage
            .captured_photo_vms
            .get(photo_index.max(0) as usize)
            .copied()
            .and_then(|vm_id| self.world.anm.get_vm_mut(vm_id))
            .map(|vm| (vm.sprite_width, vm.sprite_height))
            .filter(|&(w, h)| w > 0.0 && h > 0.0);
        let Some(vm) = self.world.anm.get_vm_mut(id) else {
            return;
        };
        let Some(mut sprite) = vm.loaded_sprite else {
            return;
        };
        let (w, h) = slot_size.or(captured_size).unwrap_or((
            sprite.u_end * PHOTO_RESULT_TEXTURE_SIZE,
            sprite.v_end * PHOTO_RESULT_TEXTURE_SIZE,
        ));
        if w > 0.0 && h > 0.0 {
            sprite.u_end = w / PHOTO_RESULT_TEXTURE_SIZE;
            sprite.v_end = h / PHOTO_RESULT_TEXTURE_SIZE;
            vm.loaded_sprite = Some(sprite);
            vm.sprite_width = w;
            vm.sprite_height = h;
        }
    }

    fn prepare_result_best_shot(&mut self) {
        let best = self.world.stage.find_best_shot();
        if best < 0 {
            return;
        }
        let Some(photo_loaded) = self.photo_loaded else {
            return;
        };
        let script = best * PHOTO_ANM_CAPTURE_DISPLAY_STRIDE + PHOTO_ANM_CAPTURE_RESULT_OFFSET;
        let id = self
            .world
            .anm
            .create_vm_variant0(photo_loaded, script, 0);
        self.result_photo_vm = id;
        if id != 0 {
            self.world.anm.set_vm_flag_by_id(id, F_FLAG28, true);
        }
        self.set_result_photo_size(id, best);
        if let Some(&captured_id) = self.world.stage.captured_photo_vms.get(best as usize)
            && captured_id != 0
        {
            self.world
                .anm
                .set_pending_interrupt(captured_id, PHOTO_CAPTURE_DISPLAY_PULSE);
        }
        self.result_photo_cursor = best;
        let limit = self.world.player.camera.get_photo_limit();
        if best < limit {
            self.result_photo_count = limit;
            for index in 0..limit.max(0) as usize {
                if let Some(&captured_id) =
                    self.world.stage.captured_photo_vms.get(index)
                    && captured_id != 0
                {
                    self.world
                        .anm
                        .set_vm_flag_by_id(captured_id, F_FLAG28, true);
                }
            }
        }
    }

    fn update_result_photo_carousel(&mut self) {
        if self.result_photo_count <= 0 || self.result_photo_cursor < 0 {
            return;
        }
        let limit = self.result_photo_count;
        if self.result_photo_cursor >= limit {
            return;
        }
        let mut direction = 0i32;
        let previous = self.result_photo_cursor;
        if self.menu_nav() & LEFT != 0 {
            self.result_photo_cursor = (self.result_photo_cursor + limit - 1) % limit;
            direction = -1;
        }
        if self.menu_nav() & RIGHT != 0 {
            self.result_photo_cursor = (self.result_photo_cursor + 1) % limit;
            direction = 1;
        }
        if self.result_photo_cursor != previous && direction != 0 {
            let old_id = self.result_photo_vm;
            let exit_interrupt = if direction <= 0 {
                PHOTO_RESULT_PREVIEW_EXIT_LEFT + 1
            } else {
                PHOTO_RESULT_PREVIEW_EXIT_LEFT
            };
            if old_id != 0 {
                self.world
                    .anm
                    .set_pending_interrupt(old_id, exit_interrupt);
            }
            if self.result_photo_transition_vm != 0 {
                self.world
                    .anm
                    .mark_for_deletion(self.result_photo_transition_vm);
            }
            self.result_photo_transition_vm = old_id;
            if let Some(photo_loaded) = self.photo_loaded {
                let script = self.result_photo_cursor
                    * PHOTO_ANM_CAPTURE_DISPLAY_STRIDE
                    + PHOTO_ANM_CAPTURE_RESULT_OFFSET;
                let id = self
                    .world
                    .anm
                    .create_vm_variant0(photo_loaded, script, 0);
                self.result_photo_vm = id;
                if id != 0 {
                    self.world.anm.set_vm_flag_by_id(id, F_FLAG28, true);
                }
                self.set_result_photo_size(id, self.result_photo_cursor);
                let enter_interrupt = if direction > 0 {
                    PHOTO_RESULT_PREVIEW_ENTER_FROM_LEFT + 1
                } else {
                    PHOTO_RESULT_PREVIEW_ENTER_FROM_LEFT
                };
                self.world
                    .anm
                    .set_pending_interrupt(id, enter_interrupt);
            }
            if let Some(&previous_id) = self
                .world
                .stage
                .captured_photo_vms
                .get(previous as usize)
                && previous_id != 0
            {
                self.world
                    .anm
                    .set_pending_interrupt(previous_id, PHOTO_CAPTURE_DISPLAY_RESTORE);
            }
            if let Some(&new_id) = self
                .world
                .stage
                .captured_photo_vms
                .get(self.result_photo_cursor as usize)
                && new_id != 0
            {
                self.world
                    .anm
                    .set_pending_interrupt(new_id, PHOTO_CAPTURE_DISPLAY_PULSE);
            }
            self.play_cue(SOUND_MOVE_MENU);
        }
        if self.input.pressed & KEY_S != 0 {
            let photo_index = self.result_photo_cursor;
            let Some(slot) = self.world.stage.slots.get(photo_index as usize).cloned() else {
                return;
            };
            let Some(pixels) =
                Some(self.world.stage.capture_photo_pixels(photo_index, 3))
            else {
                return;
            };
            let score_index = self.world.best_shot_index;
            self.world.save_data.reset_best_shot_record(score_index);
            if let Some(entry) = self.world.save_data.score_entries.get_mut(score_index) {
                entry.score_breakdown = slot.score_breakdown;
                entry.best_shot_slow_rate = slot.slow_rate;
                entry.capture_time = slot.timestamp;
                if entry.record_header.magic == 0 {
                    entry.record_header.magic = SCENE_SCORE_RECORD_MAGIC;
                    entry.record_header.version = SCENE_SCORE_RECORD_VERSION;
                    entry.record_header.size = SCENE_SCORE_RECORD_SIZE as u32;
                    entry.index = score_index as i32;
                }
            }
            let scene = SCENE_DEFINITIONS
                .get(self.world.scene_index)
                .copied()
                .unwrap_or(SCENE_DEFINITIONS[0]);
            let rec = &mut self.world.save_data.best_shot_records[score_index];
            rec.valid = 1;
            rec.magic = crate::formats::score::RESULT_BEST_SHOT_FILE_MAGIC;
            rec.payload_format =
                crate::formats::score::RESULT_BEST_SHOT_PAYLOAD_COMMENT_AND_COMPRESSED_PIXELS;
            rec.writer_game_version =
                crate::formats::score::RESULT_BEST_SHOT_WRITER_GAME_VERSION_102A;
            rec.bytes_per_pixel = crate::formats::score::RESULT_BEST_SHOT_BGR24_BYTES;
            rec.width = slot.width as u16;
            rec.height = slot.height as u16;
            rec.score = slot.score;
            rec.group = (scene.group + 1) as u16;
            rec.scene = (scene.scene + 1) as u16;
            rec.comment = slot.comment.clone();
            rec.photo_index = photo_index;
            rec.pixel_data = Some(pixels);
            self.save_progress();
            self.play_cue(SOUND_TAKE_PHOTO);
            self.result_notification_timer = 120;
        }
    }

    fn step_result(&mut self) {
        if self.pause_loaded.is_none() || self.result_kind == 0 {
            self.step_result_fallback();
            return;
        }
        if self.step_result_exit() {
            return;
        }
        if self.result_flow == 1 {
            self.step_result_slot_select();
            self.result_flow_timer = self.result_flow_timer.wrapping_add(1);
            return;
        }
        if self.result_flow == 2 {
            self.step_result_name_entry();
            self.result_flow_timer = self.result_flow_timer.wrapping_add(1);
            return;
        }
        if self.screen_timer < RESULT_MENU_INPUT_DELAY_FRAMES {
            return;
        }
        if self.screen_timer == RESULT_MENU_INPUT_DELAY_FRAMES {
            self.update_result_selection(self.result_menu_first, self.result_menu_count, self.menu_selection);
        }
        if self.menu_nav() & UP != 0 {
            self.move_result_cursor(-1);
        }
        if self.menu_nav() & DOWN != 0 {
            self.move_result_cursor(1);
        }
        if self.result_kind == 3 {
            self.update_result_photo_carousel();
        }
        if self.input.pressed & (ENTER | PHOTO) == 0 {
            return;
        }
        match self.result_kind {
            2 => match self.menu_selection {
                0 => {
                    self.play_cue(SOUND_BACK);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_RETRY);
                }
                1 => {
                    self.play_cue(SOUND_SELECT);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_SCENE_SELECT);
                }
                _ => {
                    self.play_cue(SOUND_SELECT);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_SAVE_REPLAY);
                }
            },
            3 => match self.menu_selection {
                0 => {
                    self.play_cue(SOUND_SELECT);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_RETRY);
                }
                1 => {
                    if !self.result_next_disabled {
                        self.play_cue(SOUND_SELECT);
                        self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                        self.begin_result_exit(RESULT_EXIT_NEXT_SCENE);
                    }
                }
                2 => {
                    self.play_cue(SOUND_SELECT);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_SCENE_SELECT);
                }
                _ => {
                    self.play_cue(SOUND_SELECT);
                    self.fade_result_menu(RESULT_VM_PAUSE_TITLE);
                    self.begin_result_exit(RESULT_EXIT_SAVE_REPLAY);
                }
            },
            4 | 5 => match self.menu_selection {
                0 => {
                    self.play_cue(SOUND_SELECT);
                    self.begin_result_exit(RESULT_EXIT_REPLAY_RESTART);
                }
                1 => {
                    self.play_cue(SOUND_SELECT);
                    self.begin_result_exit(RESULT_EXIT_REPLAY_EXIT);
                }
                _ => {}
            },
            _ => {}
        }
    }
    fn step_result_fallback(&mut self) {
        let items = 3;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + items - 1) % items;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % items;
        }
        if self.menu_confirm() {
            match self.menu_selection {
                0 => self.retry_scene(),
                1 => self.return_to_scene_select(),
                2 => self.return_to_title(),
                _ => {}
            }
        }
    }

    fn draw_world_scene(&mut self, show_overlay: bool) {
        self.recorder.begin_frame();
        let clear = if self.world.card.is_some() {
            let c = self.world.clear_color;
            [
                (c & 0xff) as u8,
                ((c >> 8) & 0xff) as u8,
                ((c >> 16) & 0xff) as u8,
                ((c >> 24) & 0xff) as u8,
            ]
        } else {
            [0, 0, 0, 255]
        };
        self.recorder.clear_color = clear;
        if self.world.background.anm.is_none() {
            self.recorder.clear(Rect::FULL, clear);
        }
        self.add_hud();
        if show_overlay {
            self.world.draw_world(&mut self.recorder);
            self.recorder.set_scissor(Some(Rect::PLAYFIELD));
            for layer in 0..7 {
                self.world.anm.draw_layer(layer, &mut self.recorder);
            }
            self.recorder.set_scissor(None);
            for layer in 7..9 {
                self.world.anm.draw_layer(layer, &mut self.recorder);
            }
            self.world
                .ascii
                .draw_gui_strings_queue(&mut self.world.anm, &mut self.recorder);
            self.world
                .ascii
                .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
            if !(self.result_kind == 1 && self.pause_loaded.is_some()) {
                self.draw_pause_overlay();
            }
        } else {
            if let Some(replay) = &self.replay_playback {
                let sample_index = self.replay_frame.saturating_sub(1) / 30;
                let fps = replay.fps_samples.get(sample_index).copied().unwrap_or(0);
                let color = if i32::from(fps) < 30 {
                    0xff50_50ff
                } else if i32::from(fps) < 50 {
                    0xffa0_a0ff
                } else {
                    0xffff_ffff
                };
                self.world.ascii.color = color;
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(485.0, 452.0, 0.0),
                    format!("{fps:3}"),
                );
                self.world.ascii.color = 0xffff_ffff;
            }
            self.world.draw_playing_world(&mut self.recorder);
        }
        let transition_capture = matches!(
            self.world.player.mode,
            crate::core::player::PHOTO_PLAYER_MODE_DEATH_TRANSITION
                | crate::core::player::PHOTO_PLAYER_MODE_PHOTO_LIMIT_TRANSITION
        );
        self.gfx.set_capture_needed(
            self.world.task.capture_active || self.world.stage.capturing || transition_capture,
        );
        if let Err(e) = self.gfx.render(&self.recorder) {
            log::error!("render failed: {e:#}");
        }
    }

    fn bgra(rgb: u32, alpha: u8) -> [u8; 4] {
        [
            (rgb & 0xff) as u8,
            ((rgb >> 8) & 0xff) as u8,
            ((rgb >> 16) & 0xff) as u8,
            alpha,
        ]
    }

    fn push_centered(&mut self, y: f32, text: &str, rgb: u32, alpha: u8, scale: f32) {
        let mut width = 0.0f32;
        for ch in text.chars() {
            width += if ch.is_ascii() { 8.5 } else { 16.0 } * scale;
        }
        let x = ((640.0 - width) * 0.5).max(16.0);
        self.recorder.draw_text(
            x,
            y,
            text.to_owned(),
            Self::bgra(rgb, alpha),
            scale,
        );
    }

    fn draw_menu_theme(&mut self) {
        self.recorder.begin_frame();
        let bg = [10, 6, 12, 255];
        self.recorder.clear_color = bg;
        self.recorder.clear(Rect::FULL, bg);
        // Framed side columns and viewfinder corner brackets.
        let gold = Self::bgra(0xe8d8a0, 255);
        self.recorder.draw_rect(Rect::new(24.0, 24.0, 4.0, 432.0), gold, Blend::Alpha);
        self.recorder.draw_rect(Rect::new(612.0, 24.0, 4.0, 432.0), gold, Blend::Alpha);
        let crimson = Self::bgra(0xb31d38, 220);
        self.recorder.draw_rect(Rect::new(40.0, 40.0, 3.0, 400.0), crimson, Blend::Alpha);
        self.recorder.draw_rect(Rect::new(597.0, 40.0, 3.0, 400.0), crimson, Blend::Alpha);
        self.recorder.draw_rect(Rect::new(56.0, 34.0, 528.0, 2.0), gold, Blend::Alpha);
        self.recorder.draw_rect(Rect::new(56.0, 444.0, 528.0, 2.0), gold, Blend::Alpha);
    }

    fn draw_menu_backdrop(&mut self) {
        if self.title_loaded.is_some() {
            self.recorder.begin_frame();
            let bg = [0, 0, 0, 255];
            self.recorder.clear_color = bg;
            self.recorder.clear(Rect::FULL, bg);
            for layer in 0..9 {
                self.world.anm.draw_layer(layer, &mut self.recorder);
            }
            self.recorder
                .draw_rect(Rect::new(48.0, 48.0, 544.0, 384.0), [0, 0, 0, 170], Blend::Alpha);
        } else {
            self.draw_menu_theme();
        }
    }

    fn draw_pause_overlay(&mut self) {
        self.recorder
            .draw_rect(Rect::FULL, [0, 0, 0, 185], Blend::Alpha);
        self.push_centered(130.0, "PAUSED", 0xe8d8a0, 255, 1.8);
        let items = ["Resume", "Retry", "Scene Select", "Quit to Title"];
        for (i, item) in items.iter().enumerate() {
            let selected = i == self.menu_selection;
            let text = if selected {
                format!("> {item} <")
            } else {
                (*item).to_owned()
            };
            self.push_centered(
                220.0 + i as f32 * 38.0,
                &text,
                if selected { 0xffe9b0 } else { 0xb0b0c0 },
                if selected { 255 } else { 190 },
                1.15,
            );
        }
        self.push_centered(
            415.0,
            "Enter/Z: confirm   Esc/X: resume",
            0x9a9080,
            190,
            0.85,
        );
    }

    fn draw_title_layers(&mut self) {
        self.recorder.begin_frame();
        let bg = [0, 0, 0, 255];
        self.recorder.clear_color = bg;
        self.recorder.clear(Rect::FULL, bg);
        for layer in 0..9 {
            self.world.anm.draw_layer(layer, &mut self.recorder);
        }
    }

    fn draw_title_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.draw_title_layers();
            return;
        }
        self.draw_menu_theme();
        self.push_centered(96.0, "東方文花帖　～ Shoot the Bullet.", 0xffe9b0, 255, 1.35);
        self.push_centered(140.0, "TH095-rs — Touhou 9.5 Photo Game", 0xb85a6a, 255, 0.85);
        let items = ["Start Game", "Replay", "Music Room", "Options", "Help", "Quit"];
        for (i, item) in items.iter().enumerate() {
            let selected = i == self.menu_selection;
            let text = if selected {
                format!("> {item} <")
            } else {
                (*item).to_owned()
            };
            self.push_centered(
                202.0 + i as f32 * 34.0,
                &text,
                if selected { 0xffe9b0 } else { 0xb0b0c0 },
                if selected { 255 } else { 180 },
                1.2,
            );
        }
        self.push_centered(
            405.0,
            "Up/Down: select   Enter/Z: confirm",
            0x9a9080,
            190,
            0.85,
        );
        let version = crate::version::label();
        self.push_centered(448.0, &version, 0x6f6870, 220, 0.65);
    }

    fn draw_scene_select_menu(&mut self) {
        if self.title_loaded.is_some() {
            let world = &self.world;
            let total_score: i32 = world.save_data.score_entries.iter().map(|e| e.score).sum();
            let success = world.save_data.count_captured_scenes();
            let index = self.selected_score_entry_index.min(world.save_data.score_entries.len().saturating_sub(1));
            let entry = world
                .save_data
                .score_entries
                .get(index)
                .copied()
                .unwrap_or_default();
            let slow_rate = entry.high_score_slow_rate;
            let best_slow_rate = entry.best_shot_slow_rate;
            let locked = entry.flag_bits.best_shot_locked();
            self.world.ascii.strings.clear();
            self.world.ascii.scale_x = 1.0;
            self.world.ascii.scale_y = 1.0;
            self.world.ascii.color = 0xffff_ffff;
            let mut add = |x: f32, y: f32, text: String, color: u32, scale: f32| {
                self.world.ascii.color = color;
                self.world.ascii.scale_x = scale;
                self.world.ascii.scale_y = scale;
                self.world
                    .ascii
                    .add_string(crate::core::types::Float3::new(x, y, 0.0), text);
            };
            add(516.0, 34.0, format!("{:08}\n", total_score), 0xffff_ffff, 1.0);
            add(
                468.0,
                48.0,
                format!("{:2} Scene Success\n", success),
                0xffff_ffff,
                1.0,
            );
            add(
                242.0,
                332.0,
                format!("High Score {:06}", entry.score),
                0xffff_ffff,
                1.0,
            );
            add(
                242.0,
                346.0,
                format!("Slow Rate  {:2.0}%", slow_rate),
                0xff80_d0d0,
                1.0,
            );
            if self.scene_show_rates {
                add(
                    382.0,
                    285.0,
                    format!("{:2.0}%", best_slow_rate),
                    0xffc0_e0e0,
                    0.75,
                );
            }
            if locked {
                add(435.0, 124.0, "L".to_owned(), 0xffc0_e0e0, 0.75);
            }
            self.world.ascii.color = 0xffff_ffff;
            self.world.ascii.scale_x = 1.0;
            self.world.ascii.scale_y = 1.0;
            self.draw_title_layers();
            self.world
                .ascii
                .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
            return;
        }
        self.draw_scene_select_menu_fallback();
    }

    fn draw_scene_select_menu_fallback(&mut self) {
        self.draw_menu_backdrop();
        self.push_centered(62.0, "SCENE SELECT", 0xffe9b0, 255, 1.45);
        self.push_centered(
            100.0,
            &format!("Group {}/{}", self.menu_group + 1, SCENE_GROUP_COUNT),
            0xdfefff,
            255,
            0.95,
        );
        let groups = scene_groups();
        let scenes = groups[self.menu_group];
        let unlocked = self
            .world
            .save_data
            .is_scene_group_unlocked(self.menu_group);
        if !unlocked {
            self.push_centered(
                150.0,
                "LOCKED — capture photos to unlock this group",
                0xc04060,
                255,
                0.95,
            );
        } else {
            for (i, scene) in scenes.iter().enumerate() {
                let selected = i == self.menu_selection;
                let entry = &self.world.save_data.score_entries[scene.score_entry_index];
                let best = entry.score_breakdown.final_score;
                let captured = entry.flag_bits.captured();
                let label = if self.menu_group != 10 {
                    format!(
                        "{}{}-{}  {:<6}  Best {:07}",
                        if selected { ">" } else { " " },
                        scene.group + 1,
                        scene.scene + 1,
                        if captured { "CLEAR" } else { "" },
                        best
                    )
                } else {
                    format!(
                        "{}EX-{}  {:<6}  Best {:07}",
                        if selected { ">" } else { " " },
                        scene.scene + 1,
                        if captured { "CLEAR" } else { "" },
                        best
                    )
                };
                self.recorder.draw_text(
                    118.0,
                    162.0 + i as f32 * 30.0,
                    label,
                    Self::bgra(if selected { 0xffe9b0 } else { 0xb0b0c0 }, if selected { 255 } else { 190 }),
                    if selected { 1.05 } else { 0.95 },
                );
            }
        }
        self.push_centered(
            420.0,
            "Left/Right: group   Up/Down: scene   Enter/Z: play   Esc/X: back",
            0x9a9080,
            190,
            0.78,
        );
    }

    fn draw_options_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.draw_title_layers();
            return;
        }
        self.draw_menu_backdrop();
        self.push_centered(95.0, "OPTIONS", 0xffe9b0, 255, 1.5);
        let entries = [
            format!("Music Volume   < {:3} >", self.cfg.music_volume),
            format!("SFX Volume     < {:3} >", self.cfg.sfx_volume),
            "Back".to_owned(),
        ];
        for (i, entry) in entries.iter().enumerate() {
            let selected = i == self.menu_selection;
            let text = if selected {
                format!("> {entry} <")
            } else {
                entry.clone()
            };
            self.push_centered(
                205.0 + i as f32 * 44.0,
                &text,
                if selected { 0xffe9b0 } else { 0xb0b0c0 },
                if selected { 255 } else { 185 },
                1.15,
            );
        }
        self.push_centered(
            405.0,
            "Up/Down: select   Left/Right: adjust   Enter/Esc: back",
            0x9a9080,
            190,
            0.85,
        );
    }

    fn draw_result_menu(&mut self) {
        if self.pause_loaded.is_some() && self.result_kind != 0 {
            self.recorder.begin_frame();
            let clear = [0, 0, 0, 255];
            self.recorder.clear_color = clear;
            self.recorder.clear(Rect::FULL, clear);
            for layer in 0..9 {
                self.world.anm.draw_layer(layer, &mut self.recorder);
            }
            if self.result_flow == 1 {
                self.world.ascii.strings.clear();
                self.world.ascii.scale_x = 1.0;
                self.world.ascii.scale_y = 1.0;
                self.world.ascii.color = 0xffff_ffff;
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(RESULT_TITLE_X, RESULT_TITLE_Y, 0.0),
                    "Select Replay Number",
                );
                for index in 0..REPLAY_NUMBERED_SLOT_COUNT {
                    let selected = index == self.menu_selection;
                    self.world.ascii.color = if selected {
                        0xffff_ffff
                    } else {
                        RESULT_UNSELECTED_SLOT_COLOR
                    };
                    let text = match self
                        .replay_slots
                        .get(index)
                        .and_then(|slot| slot.as_ref())
                    {
                        Some(slot) => {
                            let input = &slot.input;
                            let level = if input.scene_group == SCENE_EXTRA_GROUP as i8 {
                                "EX".to_owned()
                            } else {
                                format!("{:2}", input.scene_group + 1)
                            };
                            let scene = format!("{}", input.scene_index + 1);
                            let date = replay_timestamp_text(input.timestamp);
                            let replay_name = replay_name_text(&input.replay_name);
                            format!(
                                "No.{:02} {} {}-{} {} {:6}",
                                index + 1,
                                replay_name,
                                level,
                                scene,
                                date,
                                input.score
                            )
                        }
                        None => format!(
                            "No.{:02} -------- -- - --/-- --:--",
                            index + 1
                        ),
                    };
                    self.world.ascii.add_string(
                        crate::core::types::Float3::new(
                            RESULT_LIST_X,
                            RESULT_LIST_Y + index as f32 * RESULT_LIST_LINE_HEIGHT,
                            0.0,
                        ),
                        text,
                    );
                }
                self.world.ascii.color = 0xffff_ffff;
                self.world
                    .ascii
                    .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
                return;
            }
            if self.result_flow == 2 {
                self.world.ascii.strings.clear();
                self.world.ascii.scale_x = 1.0;
                self.world.ascii.scale_y = 1.0;
                self.world.ascii.color = 0xffff_ffff;
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(RESULT_TITLE_X, RESULT_TITLE_Y, 0.0),
                    "Replay Name Regist",
                );
                self.world.ascii.color = RESULT_NAME_CURSOR_COLOR;
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(
                        self.result_name_cursor as f32 * RESULT_NAME_CHAR_WIDTH
                            + RESULT_NAME_CURSOR_X,
                        RESULT_NAME_ROW_Y,
                        0.0,
                    ),
                    "_",
                );
                self.world.ascii.color = 0xffff_ffff;
                let replay_name = String::from_utf8_lossy(
                    &self.result_replay_name[..RESULT_NAME_LENGTH],
                )
                .into_owned();
                let scene = SCENE_DEFINITIONS.get(self.world.scene_index).copied();
                let level = match scene {
                    Some(scene) if scene.group == SCENE_EXTRA_GROUP => "EX".to_owned(),
                    Some(scene) => format!(" {}", scene.group + 1),
                    None => " 0".to_owned(),
                };
                let scene_number = scene.map_or(1, |scene| scene.scene + 1);
                let timestamp = self
                    .result_replay_source
                    .as_ref()
                    .map_or(0, |replay| replay.input.timestamp);
                let (month, day, hour, minute) = timestamp_clock_parts(timestamp);
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(
                        RESULT_LIST_X,
                        RESULT_NAME_ROW_Y,
                        0.0,
                    ),
                    format!(
                        "No.{:02} {} {}-{} {:02}/{:02} {:02}:{:02} {:6}",
                        self.menu_selection + 1,
                        replay_name,
                        level,
                        scene_number,
                        month,
                        day,
                        hour,
                        minute,
                        self.world.task.score
                    ),
                );
                for row in 0..RESULT_KEYBOARD_ROWS {
                    let line_y = RESULT_KEYBOARD_Y + row as f32 * RESULT_KEY_SPACING_Y;
                    for column in 0..RESULT_KEYBOARD_COLUMNS {
                        let column_x = RESULT_KEYBOARD_X
                            + (column + 1) as f32 * RESULT_KEY_SPACING_X;
                        let index = row * RESULT_KEYBOARD_COLUMNS + column;
                        let mut offset = 0.0f32;
                        if index == self.result_keyboard_selection {
                            self.world.ascii.color = RESULT_SELECTED_KEY_COLOR;
                            let phase = self.result_flow_timer
                                % (RESULT_KEY_PULSE_HALF_FRAMES * 2);
                            let scale = if phase < RESULT_KEY_PULSE_HALF_FRAMES {
                                phase as f32 * RESULT_KEY_PULSE_RANGE
                                    / RESULT_KEY_PULSE_HALF_FRAMES as f32
                                    + RESULT_KEY_PULSE_MIN_SCALE
                            } else {
                                RESULT_KEY_PULSE_MAX_SCALE
                                    - (self.result_flow_timer
                                        % RESULT_KEY_PULSE_HALF_FRAMES)
                                        as f32
                                        * RESULT_KEY_PULSE_RANGE
                                        / RESULT_KEY_PULSE_HALF_FRAMES as f32
                            };
                            self.world.ascii.scale_x = scale;
                            self.world.ascii.scale_y = scale;
                            offset = -(scale - 1.0) * RESULT_KEY_CENTRING;
                        } else {
                            self.world.ascii.color = RESULT_KEY_COLOR;
                            self.world.ascii.scale_x = 1.0;
                            self.world.ascii.scale_y = 1.0;
                        }
                        let key = match index {
                            RESULT_KEY_SPACE => 0x81u8,
                            RESULT_KEY_BACKSPACE => 0x7f,
                            RESULT_KEY_END => 0x80,
                            other => RESULT_ALPHABET[other],
                        };
                        self.world.ascii.add_glyph_bytes(
                            crate::core::types::Float3::new(
                                column_x + offset,
                                line_y + offset,
                                0.0,
                            ),
                            &[key],
                        );
                    }
                }
                self.world.ascii.scale_x = 1.0;
                self.world.ascii.scale_y = 1.0;
                self.world.ascii.color = 0xffff_ffff;
                self.world
                    .ascii
                    .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
                return;
            }
            if self.result_kind == 3 {
                self.world.ascii.strings.clear();
                self.world.ascii.scale_x = 1.0;
                self.world.ascii.scale_y = 1.0;
                if self.result_kind == 3 {
                    let alpha = if self.screen_timer < RESULT_STATS_FADE_FRAMES {
                        ((self.screen_timer * 255) / RESULT_STATS_FADE_DIVISOR).min(255)
                    } else {
                        255
                    };
                    let base_color = (alpha << 24) | 0x00ff_ffff;
                    let total_score: i32 = self
                        .world
                        .save_data
                        .score_entries
                        .iter()
                        .map(|e| e.score)
                        .sum();
                    let high = self
                        .world
                        .save_data
                        .score_entries
                        .get(self.world.best_shot_index)
                        .map_or(0, |e| e.score);
                    let slow = self
                        .world
                        .save_data
                        .score_entries
                        .get(self.world.best_shot_index)
                        .map_or(0.0, |e| e.high_score_slow_rate);
                    let score = self.world.task.score;
                    let best_slot = self.world.stage.find_best_shot();
                    let current_photo = if self.result_photo_cursor >= 0 {
                        self.result_photo_cursor
                    } else {
                        best_slot
                    };
                    let shot_score = if current_photo >= 0 {
                        self.world
                            .stage
                            .slots
                            .get(current_photo as usize)
                            .map_or(0, |slot| slot.score)
                    } else {
                        0
                    };
                    let shot_label = if current_photo == best_slot {
                        "  Best Shot   "
                    } else {
                        "       Shot   "
                    };
                    let add = |ascii: &mut crate::core::ascii::AsciiManager,
                               x: f32,
                               y: f32,
                               text: String,
                               color: u32| {
                        ascii.color = color;
                        ascii.add_string(crate::core::types::Float3::new(x, y, 0.0), text);
                    };
                    add(
                        &mut self.world.ascii,
                        RESULT_STATS_X,
                        RESULT_SHOT_SCORE_Y,
                        format!("{}{:06}", shot_label, shot_score),
                        base_color,
                    );
                    add(
                        &mut self.world.ascii,
                        RESULT_STATS_X,
                        RESULT_SCORE_Y,
                        format!("      Score  {:07}", score),
                        base_color,
                    );
                    add(
                        &mut self.world.ascii,
                        RESULT_STATS_X,
                        RESULT_HIGH_SCORE_Y,
                        format!(" High Score  {:07}", high),
                        base_color,
                    );
                    add(
                        &mut self.world.ascii,
                        RESULT_STATS_X,
                        RESULT_TOTAL_SCORE_Y,
                        format!("Total Score {:08}", total_score),
                        base_color,
                    );
                    let slow_color = (alpha << 24) | (RESULT_SLOW_RATE_COLOR & 0x00ff_ffff);
                    add(
                        &mut self.world.ascii,
                        RESULT_STATS_X,
                        RESULT_SLOW_RATE_Y,
                        format!("  Slow Rate      {:2.0}%", slow),
                        slow_color,
                    );
                }
                if self.result_notification_timer > 0 {
                    self.world.ascii.color = RESULT_NOTICE_COLOR;
                    self.world.ascii.add_string(
                        crate::core::types::Float3::new(RESULT_MESSAGE_X, RESULT_MESSAGE_Y, 0.0),
                        "BestShot was overwrited!",
                    );
                    self.result_notification_timer -= 1;
                }
                self.world.ascii.color = 0xffff_ffff;
                self.world
                    .ascii
                    .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
            }
            return;
        }
        self.draw_result_menu_fallback();
    }

    fn draw_result_menu_fallback(&mut self) {
        self.draw_menu_theme();
        self.push_centered(60.0, "RESULT", 0xffe9b0, 255, 1.55);
        let scene = SCENE_DEFINITIONS
            .get(self.world.scene_index)
            .copied()
            .unwrap_or(SCENE_DEFINITIONS[0]);
        let scene_label = if scene.group != 10 {
            format!("Scene {}-{}", scene.group + 1, scene.scene + 1)
        } else {
            format!("Extra Scene {}", scene.scene + 1)
        };
        self.push_centered(102.0, &scene_label, 0xdfefff, 255, 0.95);
        self.push_centered(
            134.0,
            if self.result_cleared {
                "CAPTURE COMPLETE"
            } else {
                "GAME OVER"
            },
            if self.result_cleared { 0xffe9b0 } else { 0xc04060 },
            255,
            1.25,
        );
        let entry = self
            .world
            .save_data
            .score_entries
            .get(self.world.best_shot_index)
            .copied()
            .unwrap_or_default();
        let score_lines = [
            format!("Score: {:07}", self.world.task.score),
            format!("Best: {:07}", entry.score_breakdown.final_score),
            format!("Photos taken: {}", self.world.player.camera.photos_taken),
            format!("Attempts: {}", entry.attempt_count),
        ];
        for (i, line) in score_lines.iter().enumerate() {
            self.push_centered(178.0 + i as f32 * 25.0, line, 0xd8d8e0, 255, 0.95);
        }
        let items = ["Retry", "Scene Select", "Quit to Title"];
        for (i, item) in items.iter().enumerate() {
            let selected = i == self.menu_selection;
            let text = if selected {
                format!("> {item} <")
            } else {
                (*item).to_owned()
            };
            self.push_centered(
                300.0 + i as f32 * 36.0,
                &text,
                if selected { 0xffe9b0 } else { 0xb0b0c0 },
                if selected { 255 } else { 185 },
                1.1,
            );
        }
        self.push_centered(
            435.0,
            "Up/Down: select   Enter/Z: confirm",
            0x9a9080,
            190,
            0.82,
        );
    }

    fn draw_music_room_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.draw_title_layers();
            return;
        }
        self.draw_menu_backdrop();
        self.push_centered(62.0, "MUSIC ROOM", 0xffe9b0, 255, 1.45);
        let tracks = self.audio.track_names();
        if tracks.is_empty() {
            self.push_centered(220.0, "No BGM tracks available", 0xb0b0c0, 220, 1.0);
        } else {
            for (i, track) in tracks.iter().enumerate() {
                let selected = i == self.menu_selection;
                let title = self
                    .music_entries
                    .iter()
                    .find(|entry| entry.path.ends_with(track) || track.ends_with(&entry.path))
                    .map(|entry| entry.title.as_str())
                    .unwrap_or(track.as_str());
                let text = format!(
                    "{}{:02}. {}  [{}]",
                    if selected { "> " } else { "  " },
                    i + 1,
                    title,
                    track
                );
                self.push_centered(
                    148.0 + i as f32 * 34.0,
                    &text,
                    if selected { 0xffe9b0 } else { 0xb0b0c0 },
                    if selected { 255 } else { 190 },
                    if selected { 1.0 } else { 0.9 },
                );
            }
        }
        self.push_centered(
            420.0,
            "Up/Down: track   Enter/Z: play   Esc/X: back",
            0x9a9080,
            190,
            0.82,
        );
    }

    fn draw_replay_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.world.ascii.strings.clear();
            for row in 0..REPLAY_BROWSER_ROWS_PER_PAGE {
                let index = self.replay_page * REPLAY_BROWSER_ROWS_PER_PAGE + row;
                let selected = row == self.replay_row;
                self.world.ascii.color = if selected {
                    0xffff_ffff
                } else {
                    0xff40_4040
                };
                let text = match self.replay_slots.get(index).and_then(|slot| slot.as_ref()) {
                    Some(slot) => {
                        let input = &slot.input;
                        let level = if input.scene_group == 10 {
                            "EX".to_owned()
                        } else {
                            format!("{:2}", input.scene_group + 1)
                        };
                        let scene = format!("{}", input.scene_index + 1);
                        let date = replay_timestamp_text(input.timestamp);
                        let replay_name = replay_name_text(&input.replay_name);
                        let score = input.score;
                        let slow = input.slow_rate;
                        if self.replay_page == 0 {
                            format!(
                                "No.{:02} {} {}-{} {} {:6} {:2.0}%",
                                index + 1,
                                replay_name,
                                level,
                                scene,
                                date,
                                score,
                                slow
                            )
                        } else {
                            let user_id = slot
                                .name
                                .get(7..11)
                                .unwrap_or("----");
                            format!(
                                "User{} {} {}-{} {} {:6} {:2.0}%",
                                user_id,
                                replay_name,
                                level,
                                scene,
                                date,
                                score,
                                slow
                            )
                        }
                    }
                    None => {
                        if self.replay_page == 0 {
                            format!(
                                "No.{:02} --------  *-* --/--/-- --:-- ------ --%",
                                index + 1
                            )
                        } else {
                            "User---- --------  *-* --/--/-- --:-- ------ --.-%".to_owned()
                        }
                    }
                };
                self.world.ascii.add_string(
                    crate::core::types::Float3::new(
                        104.0,
                        88.0 + row as f32 * 18.0,
                        0.0,
                    ),
                    text,
                );
            }
            self.world.ascii.color = 0xffff_ffff;
            self.draw_title_layers();
            self.world
                .ascii
                .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
            return;
        }
        self.draw_menu_backdrop();
        self.push_centered(62.0, "REPLAY", 0xffe9b0, 255, 1.45);
        let available: Vec<&ReplaySlot> = self
            .replay_slots
            .iter()
            .flatten()
            .collect();
        if available.is_empty() {
            self.push_centered(220.0, "No replays available", 0xb0b0c0, 220, 1.05);
        } else {
            let start = if self.menu_selection >= 8 {
                self.menu_selection + 1 - 8
            } else {
                0
            };
            for (row, slot) in available.iter().enumerate().skip(start).take(8) {
                let selected = row == self.menu_selection;
                let text = format!(
                    "{}{}  score {:07}",
                    if selected { "> " } else { "  " },
                    slot.name,
                    slot.input.score
                );
                self.recorder.draw_text(
                    94.0,
                    142.0 + (row - start) as f32 * 30.0,
                    text,
                    Self::bgra(if selected { 0xffe9b0 } else { 0xb0b0c0 }, if selected { 255 } else { 190 }),
                    if selected { 1.0 } else { 0.9 },
                );
            }
        }
        self.push_centered(
            425.0,
            "Up/Down: select   Enter/Z: play   Esc/X: back",
            0x9a9080,
            190,
            0.82,
        );
    }

    fn draw_help_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.draw_title_layers();
            return;
        }
        self.draw_menu_backdrop();
        self.push_centered(64.0, "HELP", 0xffe9b0, 255, 1.5);
        let lines = [
            "Move Aya: Arrow keys / WASD",
            "Aim / focus: hold X or K (Shift also focuses)",
            "Shoot: Z or J",
            "",
            "Hold AIM + PHOTO to charge the viewfinder.",
            "Release AIM while holding PHOTO to begin capture.",
            "Release PHOTO to take the photo.",
            "Compose enemies, bullets and lasers inside the frame.",
            "Each scene has a photo quota and a time limit.",
            "",
            "Pause with Esc. Resume, retry or return to the menus.",
            "Progress, Best Scores and Best Shots are saved automatically.",
        ];
        for (i, line) in lines.iter().enumerate() {
            self.push_centered(
                112.0 + i as f32 * 22.0,
                line,
                0xd8d8e0,
                235,
                0.82,
            );
        }
        self.push_centered(
            430.0,
            "Enter/Z or Esc/X: back",
            0x9a9080,
            190,
            0.82,
        );
    }

    fn draw(&mut self) {
        match self.screen {
            Screen::Playing => self.draw_world_scene(false),
            Screen::Paused => self.draw_world_scene(true),
            Screen::Title => {
                self.draw_title_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::SceneSelect => {
                self.draw_scene_select_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::MusicRoom => {
                self.draw_music_room_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::Replay => {
                self.draw_replay_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::Options => {
                self.draw_options_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::Help => {
                self.draw_help_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
            Screen::Result => {
                self.draw_result_menu();
                if let Err(e) = self.gfx.render(&self.recorder) {
                    log::error!("render failed: {e:#}");
                }
            }
        }
    }

    fn flush_sounds(&mut self) {
        let played = self.world.sound.flush(i32::from(self.cfg.sfx_volume));
        for effect in played {
            if effect.stop {
                self.audio.stop_se(effect.source);
            } else {
                self.audio.play_se(effect.source, effect.pan, effect.volume);
            }
        }
    }

    fn step_playing(&mut self) {
        if self.replay_attract && self.input.current & DEMO_INTERRUPT != 0 {
            self.return_to_title();
            return;
        }
        if self.world.task.capture_active || self.world.stage.capturing {
            if let Ok(img) = self.gfx.read_frame() {
                self.world.last_frame_width = img.width();
                self.world.last_frame_height = img.height();
                self.world.last_frame_rgba = Some(img.into_raw());
            }
        }
        if self.input.pressed & PAUSE != 0 {
            self.enter_pause_menu();
            return;
        }
        if self.replay_playback.is_some() {
            let frame = self
                .replay_playback
                .as_ref()
                .and_then(|replay| replay.frames.get(self.replay_frame))
                .copied();
            let Some(frame) = frame else {
                self.replay_playback = None;
                self.exit_replay_playback();
                return;
            };
            self.input.previous = self.input.current;
            self.input.current = frame.current_input;
            self.input.pressed = frame.pressed_input;
            self.input.released = frame.released_input;
            self.replay_frame += 1;
        } else if let Some(recording) = self.replay_recording.as_mut() {
            if recording.frames.len() % 30 == 0 {
                let rounded = (self.fps_sampler.current_fps() + 0.5) as u8;
                recording.fps_samples.push(rounded);
            }
            recording.frames.push(ReplayInputFrame {
                current_input: self.input.current,
                pressed_input: self.input.pressed,
                released_input: self.input.released,
            });
        }
        let warning = self.world.update(&self.input, &mut self.recorder);
        if let Some(urgent) = warning {
            self.play_cue(if urgent { 0x24 } else { 0x1b });
        }
        if self.world.task.player_death_transition_complete
            || self.world.task.photo_limit_transition_complete
            || self.world.task.result_screen_active
        {
            if self.replay_attract {
                self.return_to_title();
            } else {
                self.enter_result();
            }
        }
    }

    fn tick_fps(&mut self) {
        let timestamp = self.pacer.elapsed_secs(Instant::now());
        let active_task = matches!(self.screen, Screen::Playing | Screen::Paused | Screen::Result);
        let task = &self.world.task;
        let accumulate = active_task
            && !task.result_screen_active
            && !task.capture_active
            && !task.gameplay_load_active
            && !task.player_death_transition_complete
            && !task.photo_limit_transition_complete;
        let reset_sample = task.reset_fps_sample;
        if self.fps_sampler.tick(timestamp, accumulate, reset_sample) {
            self.world.task.reset_fps_sample = false;
            self.world.slow_rate = self.fps_sampler.slow_rate();
        }
    }

    fn step_frame(&mut self) {
        let previous_screen = self.screen;
        self.poll_input();
        if !matches!(self.screen, Screen::Playing | Screen::Paused) {
            if self.screen == Screen::Result && self.result_kind != 0 {
                self.refresh_result_anm_layers();
            } else {
                self.world.anm.suppress_vm_update = false;
                self.world.anm.suppress_vm_draw = false;
                self.world.anm.update_primary();
                self.world.anm.update_secondary();
            }
            if self.title_loaded.is_some() {
                self.sync_title_backgrounds();
            }
        } else if self.screen == Screen::Paused && self.result_kind != 0 {
            self.refresh_result_anm_layers();
        }
        match self.screen {
            Screen::Title => self.step_title(),
            Screen::SceneSelect => self.step_scene_select(),
            Screen::MusicRoom => self.step_music_room(),
            Screen::Replay => self.step_replay_browser(),
            Screen::Options => self.step_options(),
            Screen::Help => self.step_help(),
            Screen::Playing => self.step_playing(),
            Screen::Paused => self.step_paused(),
            Screen::Result => self.step_result(),
        }
        if self.screen != previous_screen {
            self.screen_timer = 0;
        } else {
            self.screen_timer = self.screen_timer.wrapping_add(1);
        }
        self.ui_timer = self.ui_timer.wrapping_add(1);
        self.tick_fps();
        self.flush_sounds();
        self.audio.process_sound_commands();
        self.audio.service_bgm_fades();
        self.frame += 1;
    }

    fn save_on_exit(&mut self) {
        self.save_progress();
    }

    fn maybe_dump(&mut self) {
        let path = if let Some(p) = &self.settings.dump_frame {
            if self.settings.dump_at_frame == Some(self.frame) {
                Some(p.clone())
            } else {
                None
            }
        } else if let Some(frame) = self.settings.shot_frame
            && self.frame >= frame
        {
            Some(std::path::PathBuf::from("/tmp/th095_shot.png"))
        } else {
            None
        };
        let Some(path) = path else {
            return;
        };
        match self.gfx.read_frame() {
            Ok(img) => {
                if let Some((w, h)) = self.settings.shot_size {
                    let scaled = image::imageops::resize(
                        &img,
                        w,
                        h,
                        image::imageops::FilterType::Nearest,
                    );
                    let _ = scaled.save(&path);
                } else {
                    let _ = img.save(&path);
                }
                log::info!("dumped frame {} to {}", self.frame, path.display());
            }
            Err(e) => log::error!("capture failed: {e:#}"),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_rgba_rgba(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dx: usize,
    dy: usize,
) {
    let copy_w = src_w.min(dst_w.saturating_sub(dx));
    let copy_h = src_h.min(dst_h.saturating_sub(dy));
    for y in 0..copy_h {
        let src_start = y * src_w * 4;
        let dst_start = ((dy + y) * dst_w + dx) * 4;
        let len = copy_w * 4;
        if src_start + len <= src.len() && dst_start + len <= dst.len() {
            dst[dst_start..dst_start + len].copy_from_slice(&src[src_start..src_start + len]);
        }
    }
}

fn timestamp_parts(timestamp: i32) -> Option<(i32, i32, i32, i32)> {
    use chrono::{Datelike, TimeZone, Timelike};
    let dt = chrono::Local.timestamp_opt(i64::from(timestamp), 0).single()?;
    Some((
        dt.month().min(12) as i32,
        dt.day().min(31) as i32,
        dt.hour().min(23) as i32,
        dt.minute().min(59) as i32,
    ))
}

fn timestamp_clock_parts(timestamp: i32) -> (i32, i32, i32, i32) {
    use chrono::{Datelike, TimeZone, Timelike};
    chrono::Local
        .timestamp_opt(i64::from(timestamp), 0)
        .single()
        .map_or((0, 0, 0, 0), |dt| {
            (
                dt.month() as i32,
                dt.day() as i32,
                dt.hour() as i32,
                dt.minute() as i32,
            )
        })
}

fn split_sjis_lines(raw: &[u8]) -> Vec<&[u8]> {
    raw.split(|&b| b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .collect()
}

fn load_music_entries(source: &Source) -> Vec<MusicRoomEntry> {
    let Some(raw) = source.read("musiccmt.txt") else {
        return Vec::new();
    };
    let lines = split_sjis_lines(&raw);
    let mut entries = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if line.first() == Some(&b'@') {
            let path = crate::formats::sjis::decode(&line[1..]);
            let title = lines
                .get(i + 1)
                .map(|l| crate::formats::sjis::decode(l))
                .unwrap_or_default();
            let mut descriptions = std::array::from_fn(|_| String::new());
            for (line_index, slot) in descriptions.iter_mut().enumerate() {
                if let Some(raw_line) = lines.get(i + 2 + line_index) {
                    *slot = crate::formats::sjis::decode(raw_line);
                }
            }
            entries.push(MusicRoomEntry {
                path,
                title,
                descriptions,
            });
            i += 10;
        } else {
            i += 1;
        }
    }
    entries
}

fn replay_name_text(raw: &[u8; 9]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    crate::formats::sjis::decode(&raw[..end])
}

fn replay_timestamp_text(timestamp: i32) -> String {
    use chrono::{Datelike, TimeZone, Timelike};
    match chrono::Local.timestamp_opt(i64::from(timestamp), 0).single() {
        Some(dt) => format!(
            "{:02}/{:02}/{:02} {:02}:{:02}",
            dt.year().rem_euclid(100),
            dt.month(),
            dt.day(),
            dt.hour(),
            dt.minute()
        ),
        None => "--/--/-- --:--".to_owned(),
    }
}

fn select_scene(settings: &Settings) -> usize {
    let group = settings.scene_group.unwrap_or(0);
    let scene = settings.scene.unwrap_or(0);
    SCENE_DEFINITIONS
        .iter()
        .position(|s| s.group == group && s.scene == scene)
        .unwrap_or(0)
}

/// File written once when the startup report contains a `[FAIL]` line.
pub const STARTUP_FAILURE_LOG_FILE: &str = "startup-failure.log";
const STARTUP_FAILURE_LOG_MAX_BYTES: usize = 8 * 1024;
const STARTUP_FAILURE_LOG_TRUNCATED: &str = "\n... (truncated)\n";
const STARTUP_AUDIO_LOG_LINES: usize = 32;

/// Human-readable name for the configured BGM playback mode.
#[must_use]
const fn music_mode_label(mode: u8) -> &'static str {
    match mode {
        0 => "OFF",
        1 => "WAV",
        2 => "MIDI",
        _ => "UNKNOWN",
    }
}

fn format_startup_env_pair(name: &str, value: Option<&str>) -> String {
    match value {
        Some("") => format!("{name}=<empty>"),
        Some(value) => format!("{name}={value}"),
        None => format!("{name}=<unset>"),
    }
}

fn startup_env_value(name: &str) -> String {
    let value = std::env::var(name).ok();
    format_startup_env_pair(name, value.as_deref())
}

fn truncate_startup_log(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let limit = max_bytes.saturating_sub(STARTUP_FAILURE_LOG_TRUNCATED.len());
    let mut cut = limit.min(text.len());
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text.truncate(cut);
    text.push_str(STARTUP_FAILURE_LOG_TRUNCATED);
    text
}

fn unix_timestamp_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn absolute_path(path: std::path::PathBuf) -> std::path::PathBuf {
    if path.is_absolute() {
        return path;
    }
    match std::env::current_dir() {
        Ok(cwd) => cwd.join(path),
        Err(_) => path,
    }
}

#[cfg(feature = "platform")]
struct StartupDiagnostics {
    report_lines: Vec<String>,
    failures: Vec<String>,
    video_adapter: Option<&'static str>,
    video_error: Option<&'static str>,
    audio_status: Result<String, String>,
    bgm_tracks: usize,
    sfx_clips: usize,
    archive_ok: bool,
    bgm_dat_ok: bool,
    gamepads: Option<usize>,
    config_from_file: bool,
    config_path: String,
    music_mode: u8,
    sfx_on: u8,
}

#[cfg(feature = "platform")]
fn format_startup_failure_log(diag: &StartupDiagnostics) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "th095 startup failure diagnostics");
    let _ = writeln!(out, "version: {}", crate::version::label());
    let _ = writeln!(out, "title: {WINDOW_TITLE}");
    let _ = writeln!(
        out,
        "target: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(out, "timestamp_unix: {}", unix_timestamp_secs());
    let cwd = match std::env::current_dir() {
        Ok(dir) => dir.display().to_string(),
        Err(_) => "<unknown>".to_owned(),
    };
    let _ = writeln!(out, "working_directory: {cwd}");
    let _ = writeln!(out);

    let _ = writeln!(out, "startup report:");
    for line in &diag.report_lines {
        let _ = writeln!(out, "  {line}");
    }
    let failed = if diag.failures.is_empty() {
        "none".to_owned()
    } else {
        diag.failures.join(", ")
    };
    let _ = writeln!(out, "failed_checks: {failed}");
    let _ = writeln!(out);

    let _ = writeln!(out, "video:");
    let _ = writeln!(
        out,
        "  backend: {}",
        crate::render::gfx::VIDEO_BACKEND_NAME
    );
    let _ = writeln!(
        out,
        "  adapter: {}",
        diag.video_adapter.unwrap_or("<none>")
    );
    let _ = writeln!(
        out,
        "  init_error: {}",
        diag.video_error.unwrap_or("<none>")
    );
    let _ = writeln!(out, "audio:");
    match &diag.audio_status {
        Ok(description) => {
            let _ = writeln!(out, "  status: OK");
            let _ = writeln!(out, "  backend: {description}");
        }
        Err(error) if error.contains("TH095_NO_AUDIO") => {
            let _ = writeln!(out, "  status: SKIP");
            let _ = writeln!(out, "  reason: {error}");
        }
        Err(error) => {
            let _ = writeln!(out, "  status: FAIL");
            let _ = writeln!(out, "  error: {error}");
        }
    }
    let _ = writeln!(out, "  bgm_tracks_available: {}", diag.bgm_tracks);
    let _ = writeln!(out, "  sfx_clips_loaded: {}", diag.sfx_clips);
    let _ = writeln!(out, "assets:");
    let _ = writeln!(
        out,
        "  th095.dat: {}",
        if diag.archive_ok { "OK" } else { "MISSING/FAILED" }
    );
    let _ = writeln!(
        out,
        "  thbgm.dat: {}",
        if diag.bgm_dat_ok { "OK" } else { "MISSING" }
    );
    let _ = writeln!(out, "input:");
    match diag.gamepads {
        Some(count) => {
            let _ = writeln!(out, "  gamepads_detected: {count}");
        }
        None => {
            let _ = writeln!(out, "  gamepads: disabled by TH095_NO_GAMEPAD");
        }
    }
    let _ = writeln!(out, "config:");
    let _ = writeln!(
        out,
        "  source: {}",
        if diag.config_from_file {
            "th095.cfg"
        } else {
            "defaults"
        }
    );
    let _ = writeln!(out, "  resolved_path: {}", diag.config_path);
    let _ = writeln!(
        out,
        "  music_mode: {} ({})",
        music_mode_label(diag.music_mode),
        diag.music_mode
    );
    let _ = writeln!(
        out,
        "  sfx: {}",
        if diag.sfx_on != 0 { "ON" } else { "OFF" }
    );
    let _ = writeln!(out, "environment:");
    for name in [
        "XDG_RUNTIME_DIR",
        "WAYLAND_DISPLAY",
        "PULSE_SERVER",
        "XDG_DATA_HOME",
        "TH095_ASSETS_DIR",
        "TH095_DIR",
        "TH095_HEADLESS",
        "TH095_FAST_FRAMES",
        "TH095_NO_AUDIO",
        "TH095_AUDIO_DEBUG",
        "TH095_NO_GAMEPAD",
        "TH095_INPUT",
        "RUST_LOG",
    ] {
        let _ = writeln!(out, "  {}", startup_env_value(name));
    }

    let mut audio_lines: Vec<String> = crate::audio::audio::recent_audio_debug()
        .into_iter()
        .filter(|line| !line.starts_with("sfx decoded "))
        .collect();
    if audio_lines.len() > STARTUP_AUDIO_LOG_LINES {
        audio_lines = audio_lines.split_off(audio_lines.len() - STARTUP_AUDIO_LOG_LINES);
    }
    let _ = writeln!(out, "recent audio log:");
    if audio_lines.is_empty() {
        let _ = writeln!(out, "  <none>");
    } else {
        for line in audio_lines {
            let _ = writeln!(out, "  {line}");
        }
    }
    truncate_startup_log(out, STARTUP_FAILURE_LOG_MAX_BYTES)
}

#[cfg(feature = "platform")]
fn write_startup_failure_log(
    game_dir: &std::path::Path,
    contents: &str,
) -> Result<std::path::PathBuf, String> {
    let path = absolute_path(game_dir.to_path_buf()).join(STARTUP_FAILURE_LOG_FILE);
    std::fs::write(&path, contents)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// Prints the seven-line startup subsystem summary before the title screen.
/// When any subsystem reports `[FAIL]`, writes one compact diagnostics file and
/// prints its location below the summary.
#[cfg(feature = "platform")]
fn print_startup_status(r: &mut Running) {
    use std::io::Write as _;

    let cfg = r.cfg;
    let tracks = r.audio.bgm_track_count();
    let sfx = r.audio.sfx_clip_count();
    let archive_ok = r.source.has_archive();
    let bgm_dat_ok = crate::sources::find_file(&r.source.dir, "thbgm.dat").is_file();
    let config_from_file = r.config_from_file;
    let config_base = r
        .save_dir
        .clone()
        .unwrap_or_else(|| r.source.dir.clone());
    let config_path = absolute_path(config_base.join("th095.cfg"))
        .display()
        .to_string();
    let gamepads = if std::env::var_os("TH095_NO_GAMEPAD").is_some() {
        None
    } else {
        Some(r.joystick.connected_count())
    };
    let audio = crate::audio::audio::audio_status();
    let video_adapter = crate::render::gfx::video_adapter_info();
    let video_error = crate::render::gfx::video_init_error();
    let mut failures = Vec::new();
    let mut report_lines = Vec::with_capacity(7);

    report_lines.push(format!(
        "{} — {}",
        crate::version::label(),
        WINDOW_TITLE
    ));
    if let Some(adapter) = video_adapter {
        report_lines.push(format!(
            "[ OK ] Video: {} — {adapter}",
            crate::render::gfx::VIDEO_BACKEND_NAME
        ));
    } else {
        let reason = video_error.unwrap_or("backend not initialized");
        report_lines.push(format!(
            "[FAIL] Video: {} — {reason}",
            crate::render::gfx::VIDEO_BACKEND_NAME
        ));
        failures.push("Video".to_owned());
    }
    match &audio {
        Ok(description) if tracks > 0 && sfx > 0 => {
            report_lines.push(format!("[ OK ] Audio: {description}"));
        }
        Ok(description) => {
            report_lines.push(format!(
                "[FAIL] Audio: {description} — {tracks} BGM tracks, {sfx} SFX loaded"
            ));
            failures.push("Audio".to_owned());
        }
        Err(err) if err.contains("TH095_NO_AUDIO") => {
            report_lines.push(format!("[SKIP] Audio: {err}"));
        }
        Err(err) => {
            report_lines.push(format!("[FAIL] Audio: {err}"));
            failures.push("Audio".to_owned());
        }
    }
    if let Some(count) = gamepads {
        report_lines.push(format!(
            "[ OK ] Input: Wayland keyboard/mouse + gamepad hotplug — {count} gamepad(s) detected"
        ));
    } else {
        report_lines.push(
            "[ OK ] Input: Wayland keyboard/mouse — gamepad disabled by TH095_NO_GAMEPAD"
                .to_owned(),
        );
    }
    let assets_tag = if archive_ok && bgm_dat_ok {
        "[ OK ]"
    } else if archive_ok {
        "[WARN]"
    } else {
        "[FAIL]"
    };
    if !archive_ok {
        failures.push("Assets".to_owned());
    }
    report_lines.push(format!(
        "{assets_tag} Assets: th095.dat {}, thbgm.dat {} — {tracks} BGM tracks, {sfx} SFX loaded",
        if archive_ok { "OK" } else { "MISSING" },
        if bgm_dat_ok { "OK" } else { "MISSING" },
    ));
    let sfx_on = cfg.play_sounds != 0;
    let config_ok = cfg.music_mode != 0 || sfx_on;
    report_lines.push(format!(
        "{} Config: {} — music={}, SFX={}",
        if config_ok { "[ OK ]" } else { "[WARN]" },
        if config_from_file {
            "th095.cfg"
        } else {
            "defaults"
        },
        music_mode_label(cfg.music_mode),
        if sfx_on { "ON" } else { "OFF" },
    ));
    report_lines.push("[ OK ] Startup complete — opening title screen".to_owned());

    for line in &report_lines {
        println!("{line}");
    }
    if !failures.is_empty() {
        let diag = StartupDiagnostics {
            report_lines: report_lines.clone(),
            failures,
            video_adapter,
            video_error,
            audio_status: audio,
            bgm_tracks: tracks,
            sfx_clips: sfx,
            archive_ok,
            bgm_dat_ok,
            gamepads,
            config_from_file,
            config_path,
            music_mode: cfg.music_mode,
            sfx_on: cfg.play_sounds,
        };
        let contents = format_startup_failure_log(&diag);
        match write_startup_failure_log(&config_base, &contents) {
            Ok(path) => println!("[INFO] Startup diagnostics saved to: {}", path.display()),
            Err(error) => println!("[WARN] Could not save startup diagnostics: {error}"),
        }
    }
    let _ = std::io::stdout().flush();
}

#[cfg(feature = "platform")]
enum Shell {
    Loading,
    Running(Box<Running>),
}

#[cfg(feature = "platform")]
enum UserEvent {
    Ready(Box<Running>),
    Failed { msg: String },
}

#[cfg(feature = "platform")]
struct App {
    shell: Shell,
    window: Option<Arc<Window>>,
    step: Option<std::pin::Pin<Box<dyn std::future::Future<Output = UserEvent>>>>,
    setup: Settings,
    source: Source,
    display: Display,
}

#[cfg(feature = "platform")]
#[derive(Clone, Copy)]
struct Display {
    alt: bool,
    fullscreen: bool,
    headless: bool,
}

#[cfg(feature = "platform")]
impl App {
    fn new(source: Source, s: Settings) -> Self {
        let headless = s.headless;
        let save_dir = s.save_dir.clone().or_else(|| Some(source.dir.clone()));
        let cfg = save_dir
            .as_deref()
            .and_then(|d| std::fs::read(crate::sources::find_file(d, "th095.cfg")).ok())
            .as_deref()
            .map(Config::from_bytes)
            .unwrap_or_default();
        Self {
            shell: Shell::Loading,
            window: None,
            step: None,
            display: Display {
                alt: false,
                fullscreen: !headless && cfg.windowed == 0,
                headless,
            },
            setup: s,
            source,
        }
    }

    fn window(&self) -> &Arc<Window> {
        self.window.as_ref().expect("window")
    }

    fn spawn(
        &mut self,
        el: &ActiveEventLoop,
        fut: impl std::future::Future<Output = UserEvent> + 'static,
    ) {
        self.step = Some(Box::pin(fut));
        self.poll_step(el);
    }

    fn poll_step(&mut self, el: &ActiveEventLoop) {
        let Some(mut fut) = self.step.take() else {
            return;
        };
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match fut.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(ev) => {
                el.set_control_flow(ControlFlow::Wait);
                self.user_event(el, ev);
            }
            std::task::Poll::Pending => {
                self.step = Some(fut);
                el.set_control_flow(ControlFlow::Poll);
            }
        }
    }

    fn set_fullscreen(&mut self, on: bool) {
        if self.display.headless {
            return;
        }
        self.display.fullscreen = on;
        let window = self.window();
        if on {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            window.set_fullscreen(None);
            let _ = window.request_inner_size(LogicalSize::new(
                DEFAULT_WINDOW_WIDTH,
                DEFAULT_WINDOW_HEIGHT,
            ));
        }
    }

    fn report_failure(&mut self, el: &ActiveEventLoop, msg: &str) {
        crate::crashlog::report("start-up failure", msg, None);
        eprintln!("th095: The game could not start:\n{msg}");
        el.exit();
    }

    fn close(&mut self, el: &ActiveEventLoop) {
        if let Shell::Running(r) = &mut self.shell {
            r.save_on_exit();
        }
        el.exit();
    }
}

#[cfg(feature = "platform")]
impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            el.create_window(window_attrs(
                self.display.fullscreen,
                self.display.headless,
            ))
            .expect("window"),
        );
        if self.display.fullscreen && !self.display.headless {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else if !self.display.headless {
            let _ = window.request_inner_size(LogicalSize::new(
                DEFAULT_WINDOW_WIDTH,
                DEFAULT_WINDOW_HEIGHT,
            ));
        }
        self.window = Some(window.clone());
        let display = el.owned_display_handle();
        let s = self.setup.clone();
        let source = self.source.clone();
        self.spawn(el, async move {
            let gfx = match Gfx::new(window.clone(), display).await {
                Ok(g) => g,
                Err(e) => return failed(e).await,
            };
            match Running::new(gfx, source, s) {
                Ok(r) => UserEvent::Ready(Box::new(r)),
                Err(e) => failed(e).await,
            }
        });
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: UserEvent) {
        match ev {
            UserEvent::Ready(mut r) => {
                if !r.settings.is_tool_run() {
                    print_startup_status(&mut r);
                }
                r.pacer.start(Instant::now());
                self.shell = Shell::Running(r);
                self.window().request_redraw();
            }
            UserEvent::Failed { msg } => self.report_failure(el, &msg),
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.step.is_some() {
            self.poll_step(el);
            return;
        }
        if let Shell::Running(r) = &mut self.shell {
            if r.quit {
                self.close(el);
                return;
            }
            let now = Instant::now();
            match r.pacer.poll(now) {
                Tick::Run(_) => {
                    if r.pacer.is_fast() {
                        el.set_control_flow(ControlFlow::Poll);
                    }
                    self.window().request_redraw();
                }
                Tick::Wait(_) => {
                    el.set_control_flow(ControlFlow::WaitUntil(r.pacer.next_deadline()));
                }
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => self.close(el),
            WindowEvent::ModifiersChanged(m) => {
                self.display.alt = m.state().alt_key();
            }
            WindowEvent::Resized(size) => {
                if let Shell::Running(r) = &mut self.shell {
                    r.gfx.resize(size.width, size.height);
                }
                self.window().request_redraw();
            }
            WindowEvent::Focused(f) => {
                if let Shell::Running(r) = &mut self.shell {
                    r.keyboard.set_focus(f);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.state == ElementState::Pressed && is_fullscreen_key(self.display.alt, k) {
                        self.set_fullscreen(!self.display.fullscreen);
                        return;
                    }
                    if let Shell::Running(r) = &mut self.shell {
                        r.keyboard.key(k, event.state == ElementState::Pressed);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let mut apply_windowed = None;
                let quit = if let Shell::Running(r) = &mut self.shell {
                    let fast = r.pacer.is_fast();
                    let steps = if fast { r.pacer.turbo().max(1) } else { 1 };
                    for _ in 0..steps {
                        r.step_frame();
                        r.maybe_dump();
                        if r.settings
                            .exit_after_frames
                            .is_some_and(|limit| r.frame >= limit)
                        {
                            r.quit = true;
                            break;
                        }
                    }
                    r.draw();
                    apply_windowed = r.pending_apply_windowed.take();
                    r.quit || r.gfx.exit_requested()
                } else {
                    false
                };
                if let Some(windowed) = apply_windowed {
                    self.set_fullscreen(windowed == 0);
                }
                if quit {
                    self.close(el);
                }
            }
            _ => {}
        }
    }
}

#[cfg(feature = "platform")]
async fn failed(e: anyhow::Error) -> UserEvent {
    log::error!("startup failed: {e:#}");
    UserEvent::Failed {
        msg: format!("{e:#}"),
    }
}

#[cfg(feature = "platform")]
fn is_fullscreen_key(alt: bool, key: KeyCode) -> bool {
    match key {
        KeyCode::F11 => true,
        KeyCode::Enter | KeyCode::NumpadEnter => alt,
        _ => false,
    }
}

#[cfg(feature = "platform")]
fn window_attrs(fullscreen: bool, headless: bool) -> winit::window::WindowAttributes {
    let attrs = Window::default_attributes()
        .with_title(WINDOW_TITLE)
        .with_visible(!headless);
    let attrs = crate::icon::attrs(attrs);
    attrs
        .with_inner_size(LogicalSize::new(
            DEFAULT_WINDOW_WIDTH,
            DEFAULT_WINDOW_HEIGHT,
        ))
        .with_resizable(false)
        .with_fullscreen((fullscreen && !headless).then_some(Fullscreen::Borderless(None)))
}

/// Runs the game window with the given data source and settings.
#[cfg(feature = "platform")]
pub fn run(source: Source, s: Settings) {
    let el = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("event loop");
    let mut app = App::new(source, s);
    if let Err(e) = el.run_app(&mut app) {
        log::error!("event loop: {e}");
    }
}

pub fn title() -> &'static str {
    WINDOW_TITLE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_title_is_exact() {
        let chars: Vec<char> = WINDOW_TITLE.chars().collect();
        assert_eq!(chars[5], '\u{3000}');
        assert_eq!(chars[6], '\u{ff5e}');
        assert!(WINDOW_TITLE.starts_with("東方文花帖\u{3000}\u{ff5e} Shoot the Bullet."));
        assert_eq!(title(), WINDOW_TITLE);
    }

    #[test]
    fn bmp_header_and_size() {
        let rgba = vec![255u8; 2 * 2 * 4];
        let bmp = encode_bmp_24_rgba(2, 2, &rgba);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 16);
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().expect("slice")), 70);
        assert_eq!(&bmp[54..70], &[255, 255, 255, 255, 255, 255, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn startup_music_mode_labels() {
        assert_eq!(music_mode_label(0), "OFF");
        assert_eq!(music_mode_label(1), "WAV");
        assert_eq!(music_mode_label(2), "MIDI");
        assert_eq!(music_mode_label(9), "UNKNOWN");
    }

    #[test]
    fn startup_log_formatting_helpers() {
        assert_eq!(format_startup_env_pair("A", None), "A=<unset>");
        assert_eq!(format_startup_env_pair("A", Some("")), "A=<empty>");
        assert_eq!(format_startup_env_pair("A", Some("1")), "A=1");
        assert_eq!(truncate_startup_log("abc".to_owned(), 16), "abc");
        let long = truncate_startup_log("é".repeat(40), 32);
        assert!(long.len() <= 32);
        assert!(long.ends_with("... (truncated)\n"));
    }
}
