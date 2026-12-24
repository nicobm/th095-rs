//! Window and frame loop on winit (Wayland-only), wgpu Vulkan and
//! oxisound-pulse audio.

use std::sync::Arc;
use std::time::Instant;

use crate::audio::audio::Audio;
use crate::core::anm::LoadedId;
use crate::core::background::Background;
use crate::core::effect::PhotoEffectManager;
use crate::core::enemy::{PHOTO_ENEMY_POOL_CAPACITY, PhotoEnemy, PhotoEnemyTimeline};
use crate::core::input::{
    AIM, DOWN, ENTER, InputBinding, LEFT, MENU, PAUSE, PHOTO, RIGHT, UP, poll_input_frame,
    script_keys_mask,
};
use crate::core::item::PhotoItemManager;
use crate::core::player::PhotoPlayer;
use crate::core::scene::{SCENE_GROUP_COUNT, SCENE_DEFINITIONS, SceneDef, scene_groups};
use crate::core::stage::PhotoStage;
use crate::core::task::{PhotoTask, ReplayMode};
use crate::core::world::PhotoWorld;
use crate::formats::cfg::Config;
use crate::formats::ecl::PhotoEclFile;
use crate::formats::score::ResultSaveData;
use crate::formats::replay::{
    Replay, ReplayFileHeader, ReplayInputData, ReplayInputFrame, demo_path,
};
use crate::formats::sht::PhotoSht;
use crate::formats::std::StageData;
use crate::joystick::Joystick;
use crate::out::drawlist::{Blend, Recorder, Renderer, Rect};
use crate::pacer::{Pacer, Tick};
use crate::platform::Keyboard;
use crate::render::gfx::Gfx;
use crate::settings::Settings;
use crate::sources::Source;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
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

struct ReplayRecording {
    frames: Vec<ReplayInputFrame>,
    rng_seed: u16,
}

#[derive(Clone)]
struct ReplayEntry {
    path: String,
    archive: bool,
    label: String,
}

struct Running {
    gfx: Gfx,
    source: Source,
    settings: Settings,
    cfg: Config,
    world: PhotoWorld,
    audio: Audio,
    recorder: Recorder,
    input: InputBinding,
    keyboard: Keyboard,
    joystick: Joystick,
    input_script: Option<(Vec<u16>, usize)>,
    script_keys: Vec<(u32, u32, u16)>,
    pacer: Pacer,
    frame: u64,
    quit: bool,
    save_dir: Option<std::path::PathBuf>,
    front_loaded: Option<LoadedId>,
    bullet_loaded: Option<LoadedId>,
    player_loaded: Option<LoadedId>,
    photo_loaded: Option<LoadedId>,
    title_loaded: Option<LoadedId>,
    title_v_loaded: Option<LoadedId>,
    title_menu_vms: [u32; 18],
    screen: Screen,
    menu_selection: usize,
    menu_group: usize,
    menu_scene: usize,
    result_cleared: bool,
    replays: Vec<ReplayEntry>,
    music_titles: Vec<(String, String)>,
    replay_recording: Option<ReplayRecording>,
    replay_playback: Option<Replay>,
    replay_frame: usize,
}

impl Running {
    fn new(gfx: Gfx, source: Source, settings: Settings) -> anyhow::Result<Self> {
        let save_dir = settings.save_dir.clone().or_else(|| Some(source.dir.clone()));
        let cfg_data = save_dir
            .as_deref()
            .and_then(|d| std::fs::read(crate::sources::find_file(d, "th095.cfg")).ok());
        let cfg = cfg_data.as_deref().map(Config::from_bytes).unwrap_or_default();
        let seed = settings.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u16)
        });
        let mut rng = crate::core::rng::Rng::seeded(seed);
        let mut alternate_rng = crate::core::rng::Rng::seeded(seed);
        alternate_rng.save_seed();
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
        let music_titles = load_music_titles(&source);
        let mut running = Self {
            gfx,
            source,
            settings,
            cfg,
            world,
            audio,
            recorder,
            input: InputBinding::default(),
            keyboard: Keyboard::new(),
            joystick: Joystick::new(),
            input_script,
            script_keys,
            pacer,
            frame: 0,
            quit: false,
            save_dir,
            front_loaded,
            bullet_loaded,
            player_loaded,
            photo_loaded,
            title_loaded,
            title_v_loaded,
            title_menu_vms: [0; 18],
            screen,
            menu_selection: 0,
            menu_group: start_group,
            menu_scene: start_scene,
            result_cleared: false,
            replays: Vec::new(),
            music_titles,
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

        self.world.task = PhotoTask::new();
        self.world.task.best_shot_index = scene.score_entry_index as i32;
        self.world.task.replay_mode = ReplayMode::Record;
        self.world.task.gameplay_load_active = false;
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
        self.world.slow_rate = 1.0;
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
        let mut word = self.keyboard.word();
        if let Some((script, index)) = &mut self.input_script {
            word = script.get(*index).copied().unwrap_or(0);
            *index += 1;
        }
        if !self.script_keys.is_empty() {
            word = script_keys_mask(&self.script_keys, self.frame);
        }
        poll_input_frame(&mut self.input, word, &pad);
        if self.input.pressed & PAUSE != 0 && self.settings.headless {
            // Keep automated runs from waiting on the unimplemented menu.
        }
    }

    fn add_hud(&mut self) {
        let scene = SCENE_DEFINITIONS
            .get(self.world.scene_index)
            .copied()
            .unwrap_or(SCENE_DEFINITIONS[0]);
        self.world.ascii.reset_strings();
        let task = &self.world.task;
        let save = &self.world.save_data;
        let best = save
            .score_entries
            .get(self.world.best_shot_index)
            .map_or(0, |e| e.score_breakdown.final_score);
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
            (64.0 + (y - 64.0) * (0xff - 0x40) as f32 / 64.0) as u32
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

    fn setup_title_anm(&mut self) {
        self.world.anm.clear_all_vms();
        self.title_menu_vms = [0; 18];
        if let Some(loaded) = self.title_loaded {
            for script in [0x66, 0x67, 0x19, 0x1a, 0x1b, 0x64, 0x65] {
                self.world
                    .anm
                    .create_vm_variant0(loaded, script, 0);
            }
            for choice in 0..6usize {
                let y = 130.0 + 38.0 * choice as f32;
                let position = crate::core::types::Float3::new(64.0, y, 0.0);
                for group in 0..3usize {
                    let script = (group * 6 + choice) as i32;
                    self.title_menu_vms[script as usize] =
                        self.world
                            .anm
                            .create_vm_at_screen(loaded, script, position, 0);
                }
            }
        }
        if let Some(loaded) = self.title_v_loaded {
            self.world.anm.create_vm_variant0(loaded, 0, 0);
        }
        self.update_title_menu_selection();
    }

    fn setup_submenu_title_anm(&mut self) {
        self.world.anm.clear_all_vms();
        self.title_menu_vms = [0; 18];
        if let Some(loaded) = self.title_loaded {
            for script in [0x66, 0x67, 0x19, 0x1a, 0x1b, 0x64, 0x65] {
                self.world
                    .anm
                    .create_vm_variant0(loaded, script, 0);
            }
        }
        if let Some(loaded) = self.title_v_loaded {
            self.world.anm.create_vm_variant0(loaded, 0, 0);
        }
    }

    fn update_title_menu_selection(&mut self) {
        for choice in 0..6usize {
            let interrupt = if choice == self.menu_selection { 2 } else { 3 };
            for group in 0..3usize {
                let script = group * 6 + choice;
                let id = self.title_menu_vms[script];
                if id != 0 {
                    self.world.anm.set_pending_interrupt(id, interrupt);
                }
            }
        }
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
            rng_seed: self.world.anm.rng.seed,
        });
    }

    fn start_scene_index_with_replay(&mut self, scene_index: usize, replay: Option<Replay>) {
        match self.load_scene(scene_index) {
            Ok(()) => {
                if let Some(scene) = SCENE_DEFINITIONS.get(scene_index) {
                    self.menu_group = scene.group;
                    self.menu_scene = scene.scene;
                }
                if let Some(replay) = replay {
                    let seed = replay.input.rng_seed;
                    self.world.anm.rng = crate::core::rng::Rng::seeded(seed);
                    self.world.anm.alternate_rng = crate::core::rng::Rng::seeded(seed);
                    self.world.anm.alternate_rng.save_seed();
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

    fn write_recorded_replay(&mut self) {
        let Some(recording) = self.replay_recording.take() else {
            return;
        };
        if recording.frames.is_empty() {
            return;
        }
        let Some(dir) = self.save_dir.clone() else {
            return;
        };
        let replay_dir = dir.join("replay");
        let _ = std::fs::create_dir_all(&replay_dir);
        let mut chosen = None;
        for i in 0..10000u32 {
            let name = format!("th95_ud{i:04}.rpy");
            let path = replay_dir.join(&name);
            if !path.exists() {
                chosen = Some((name, path));
                break;
            }
        }
        let Some((_name, path)) = chosen else {
            return;
        };
        let scene = SCENE_DEFINITIONS
            .get(self.world.scene_index)
            .copied()
            .unwrap_or(SCENE_DEFINITIONS[0]);
        let mut replay_name = [0u8; 9];
        replay_name[..6].copy_from_slice(b"Replay");
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i32);
        let replay = Replay {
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
                slow_rate: 100.0,
                unknown_0e4: [0; 0x0c],
                input_stream_size: 0,
                fps_stream_size: 0,
            },
            frames: recording.frames,
            fps_samples: Vec::new(),
        };
        let bytes = replay.to_bytes();
        if let Err(e) = std::fs::write(&path, bytes) {
            log::warn!("replay write {}: {e}", path.display());
        } else {
            log::info!("replay saved: {}", path.display());
        }
    }

    fn enter_result(&mut self) {
        let playback = self.replay_playback.is_some();
        self.replay_playback = None;
        self.replay_frame = 0;
        if !playback {
            self.save_progress();
            self.write_recorded_replay();
        }
        self.replay_recording = None;
        self.screen = Screen::Result;
        self.menu_selection = 0;
        self.result_cleared = self.world.task.photo_limit_transition_complete
            && !self.world.task.player_death_transition_complete;
        self.audio.stop_bgm();
    }

    fn refresh_replays(&mut self) {
        let mut entries = Vec::new();
        for index in 0..3usize {
            let path = demo_path(index);
            if let Some(raw) = self.source.read(&path)
                && let Some(replay) = Replay::parse(&raw)
            {
                entries.push(ReplayEntry {
                    path,
                    archive: true,
                    label: format!(
                        "Demo {}  {}-{}  Score {:07}",
                        index + 1,
                        replay.input.scene_group + 1,
                        replay.input.scene_index + 1,
                        replay.input.score
                    ),
                });
            }
        }
        if let Some(dir) = self.save_dir.clone() {
            let replay_dir = dir.join("replay");
            if let Ok(read) = std::fs::read_dir(&replay_dir) {
                let mut files: Vec<_> = read
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(|e| e.eq_ignore_ascii_case("rpy"))
                    })
                    .collect();
                files.sort();
                for path in files {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("replay")
                        .to_owned();
                    let parsed = std::fs::read(&path)
                        .ok()
                        .and_then(|raw| Replay::parse(&raw));
                    let label = match parsed {
                        Some(r) => format!(
                            "{}  {}-{}  Score {:07}",
                            name,
                            r.input.scene_group + 1,
                            r.input.scene_index + 1,
                            r.input.score
                        ),
                        None => name,
                    };
                    entries.push(ReplayEntry {
                        path: path.to_string_lossy().into_owned(),
                        archive: false,
                        label,
                    });
                }
            }
        }
        self.replays = entries;
        self.menu_selection = 0;
    }

    fn return_to_title(&mut self) {
        self.save_progress();
        self.world.anm.clear_all_vms();
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        self.world.task = PhotoTask::new();
        self.world.last_frame_rgba = None;
        self.replay_recording = None;
        self.replay_playback = None;
        self.setup_title_anm();
        self.screen = Screen::Title;
        self.menu_selection = 0;
        self.play_title_music();
    }

    fn return_to_scene_select(&mut self) {
        self.save_progress();
        self.world.anm.clear_all_vms();
        self.world.card = None;
        self.world.screen_effects.clear();
        self.world.sound.clear();
        self.world.task = PhotoTask::new();
        self.world.last_frame_rgba = None;
        if let Some(scene) = SCENE_DEFINITIONS.get(self.world.scene_index) {
            self.menu_group = scene.group;
            self.menu_scene = scene.scene;
        }
        self.replay_recording = None;
        self.replay_playback = None;
        self.setup_submenu_title_anm();
        self.screen = Screen::SceneSelect;
        self.menu_selection = 0;
        self.play_title_music();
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

    fn step_title(&mut self) {
        let count = 6;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + count - 1) % count;
            self.update_title_menu_selection();
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % count;
            self.update_title_menu_selection();
        }
        if self.menu_confirm() {
            match self.menu_selection {
                0 => {
                    self.setup_submenu_title_anm();
                    self.screen = Screen::SceneSelect;
                    self.menu_selection = 0;
                    let group = self.menu_group.min(SCENE_GROUP_COUNT - 1);
                    let max_scene = scene_groups()[group].len().saturating_sub(1);
                    self.menu_group = group;
                    self.menu_scene = self.menu_scene.min(max_scene);
                }
                1 => {
                    self.refresh_replays();
                    self.setup_submenu_title_anm();
                    self.screen = Screen::Replay;
                }
                2 => {
                    self.setup_submenu_title_anm();
                    self.screen = Screen::MusicRoom;
                    self.menu_selection = 0;
                }
                3 => {
                    self.setup_submenu_title_anm();
                    self.screen = Screen::Options;
                    self.menu_selection = 0;
                }
                4 => {
                    self.setup_submenu_title_anm();
                    self.screen = Screen::Help;
                    self.menu_selection = 0;
                }
                5 => self.quit = true,
                _ => {}
            }
        }
    }

    fn step_music_room(&mut self) {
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
        if self.menu_cancel() {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
            return;
        }
        if self.replays.is_empty() {
            return;
        }
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + self.replays.len() - 1)
                % self.replays.len();
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % self.replays.len();
        }
        if self.menu_confirm() && self.menu_selection < self.replays.len() {
            let entry = self.replays[self.menu_selection].clone();
            let raw = if entry.archive {
                self.source.read(&entry.path)
            } else {
                std::fs::read(&entry.path).ok()
            };
            let Some(replay) = raw.and_then(|bytes| Replay::parse(&bytes)) else {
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
        }
    }

    fn step_help(&mut self) {
        if self.menu_cancel() || self.menu_confirm() {
            self.setup_title_anm();
            self.screen = Screen::Title;
            self.menu_selection = 0;
        }
    }

    fn step_scene_select(&mut self) {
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
        if self.menu_confirm() {
            if self.menu_selection < scenes.len() {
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
    }

    fn step_options(&mut self) {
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
        let items = 4;
        if self.menu_nav() & UP != 0 {
            self.menu_selection = (self.menu_selection + items - 1) % items;
        }
        if self.menu_nav() & DOWN != 0 {
            self.menu_selection = (self.menu_selection + 1) % items;
        }
        if self.menu_cancel() || (self.menu_confirm() && self.menu_selection == 0) {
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

    fn step_result(&mut self) {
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
        self.world.draw_world(&mut self.recorder);
        for layer in 0..9 {
            self.world.anm.draw_layer(layer, &mut self.recorder);
        }
        self.world
            .ascii
            .draw_gui_strings_queue(&mut self.world.anm, &mut self.recorder);
        self.world
            .ascii
            .draw_strings_queue(&mut self.world.anm, &mut self.recorder);
        if show_overlay {
            self.draw_pause_overlay();
        }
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

    fn draw_title_menu(&mut self) {
        if self.title_loaded.is_some() {
            self.recorder.begin_frame();
            let bg = [0, 0, 0, 255];
            self.recorder.clear_color = bg;
            self.recorder.clear(Rect::FULL, bg);
            for layer in 0..9 {
                self.world.anm.draw_layer(layer, &mut self.recorder);
            }
            self.recorder.draw_text(
                64.0,
                452.0,
                "Up/Down: select   Enter/Z: confirm",
                Self::bgra(0xb0a890, 210),
                0.75,
            );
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
            self.push_centered(
                178.0 + i as f32 * 25.0,
                line,
                0xd8d8e0,
                255,
                0.95,
            );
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
        self.draw_menu_backdrop();
        self.push_centered(62.0, "MUSIC ROOM", 0xffe9b0, 255, 1.45);
        let tracks = self.audio.track_names();
        if tracks.is_empty() {
            self.push_centered(220.0, "No BGM tracks available", 0xb0b0c0, 220, 1.0);
        } else {
            for (i, track) in tracks.iter().enumerate() {
                let selected = i == self.menu_selection;
                let title = self
                    .music_titles
                    .iter()
                    .find(|(path, _)| path.ends_with(track) || track.ends_with(path))
                    .map(|(_, title)| title.as_str())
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
        self.draw_menu_backdrop();
        self.push_centered(62.0, "REPLAY", 0xffe9b0, 255, 1.45);
        if self.replays.is_empty() {
            self.push_centered(220.0, "No replays available", 0xb0b0c0, 220, 1.05);
        } else {
            let count = self.replays.len();
            let start = if count > 8 && self.menu_selection >= 4 {
                (self.menu_selection + 1).saturating_sub(8)
            } else {
                0
            };
            for (row, entry) in self.replays.iter().enumerate().skip(start).take(8) {
                let selected = row == self.menu_selection;
                let text = format!(
                    "{}{}",
                    if selected { "> " } else { "  " },
                    entry.label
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
            self.audio.play_se(effect.source, effect.pan, effect.volume);
        }
    }

    fn step_playing(&mut self) {
        if self.world.task.capture_active || self.world.stage.capturing {
            if let Ok(img) = self.gfx.read_frame() {
                self.world.last_frame_width = img.width();
                self.world.last_frame_height = img.height();
                self.world.last_frame_rgba = Some(img.into_raw());
            }
        }
        if self.input.pressed & PAUSE != 0 {
            self.screen = Screen::Paused;
            self.menu_selection = 0;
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
                self.setup_submenu_title_anm();
                self.screen = Screen::Replay;
                self.refresh_replays();
                return;
            };
            self.input.previous = self.input.current;
            self.input.current = frame.current_input;
            self.input.pressed = frame.pressed_input;
            self.input.released = frame.released_input;
            self.replay_frame += 1;
        } else if let Some(recording) = self.replay_recording.as_mut() {
            recording.frames.push(ReplayInputFrame {
                current_input: self.input.current,
                pressed_input: self.input.pressed,
                released_input: self.input.released,
            });
        }
        let warning = self.world.update(&self.input, &mut self.recorder);
        let _ = warning;
        self.world.anm.update_primary();
        self.world.anm.update_secondary();
        self.flush_sounds();
        if self.world.task.player_death_transition_complete
            || self.world.task.photo_limit_transition_complete
            || self.world.task.result_screen_active
        {
            self.enter_result();
        }
    }

    fn step_frame(&mut self) {
        self.poll_input();
        if !matches!(self.screen, Screen::Playing | Screen::Paused) {
            self.world.anm.update_primary();
            self.world.anm.update_secondary();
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

fn load_music_titles(source: &Source) -> Vec<(String, String)> {
    let Some(raw) = source.read("musiccmt.txt") else {
        return Vec::new();
    };
    let text = crate::formats::sjis::decode(&raw);
    let mut entries = Vec::new();
    let mut current_path: Option<String> = None;
    for raw_line in text.lines() {
        let line = raw_line.trim_matches(['\r', ' ', '\t', '\u{3000}']);
        if let Some(path) = line.strip_prefix('@') {
            current_path = Some(path.trim().to_owned());
            continue;
        }
        if let Some(path) = current_path.as_deref() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("No.") || line.contains("～") {
                entries.push((path.to_owned(), line.to_owned()));
                current_path = None;
            }
        }
    }
    entries
}

fn select_scene(settings: &Settings) -> usize {
    let group = settings.scene_group.unwrap_or(0);
    let scene = settings.scene.unwrap_or(0);
    SCENE_DEFINITIONS
        .iter()
        .position(|s| s.group == group && s.scene == scene)
        .unwrap_or(0)
}

enum Shell {
    Loading,
    Running(Box<Running>),
}

enum UserEvent {
    Ready(Box<Running>),
    Failed { msg: String },
}

struct App {
    shell: Shell,
    window: Option<Arc<Window>>,
    step: Option<std::pin::Pin<Box<dyn std::future::Future<Output = UserEvent>>>>,
    setup: Settings,
    source: Source,
    display: Display,
}

#[derive(Clone, Copy)]
struct Display {
    alt: bool,
    fullscreen: bool,
    headless: bool,
}

impl App {
    fn new(source: Source, s: Settings) -> Self {
        let headless = s.headless;
        Self {
            shell: Shell::Loading,
            window: None,
            step: None,
            display: Display {
                alt: false,
                fullscreen: !headless,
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
                    r.quit || r.gfx.exit_requested()
                } else {
                    false
                };
                if quit {
                    self.close(el);
                }
            }
            _ => {}
        }
    }
}

async fn failed(e: anyhow::Error) -> UserEvent {
    log::error!("startup failed: {e:#}");
    UserEvent::Failed {
        msg: format!("{e:#}"),
    }
}

fn is_fullscreen_key(alt: bool, key: KeyCode) -> bool {
    match key {
        KeyCode::F11 => true,
        KeyCode::Enter | KeyCode::NumpadEnter => alt,
        _ => false,
    }
}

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
}
