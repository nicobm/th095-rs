//! End-to-end headless Wayland verifier for th095-rs using real
//! 東方文花帖　～ Shoot the Bullet. assets.
//! It tests the single backend compiled into the binary: pure Vulkan by
//! default, or pure OpenGL/EGL when built with
//! `--no-default-features --features gl`.
//!
//! Usage:
//!     cargo run --example verify_gameplay -- /path/to/th095-assets
//!
//! Automated verification only: every case sets `TH095_HEADLESS=1` (hidden
//! Wayland toplevel), `TH095_FAST_FRAMES=1` (60 Hz logic without wall-clock
//! waiting) and scripted `TH095_INPUT`. Normal human play uses the visible
//! window without these switches.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, ensure};
use th095::formats::archive::Archive;
use th095::formats::replay::Replay;

const CASE_TITLE: &str = "title_boot_render";
const CASE_TITLE_MENU: &str = "title_menu_navigation_live";
const CASE_SCENE_SELECT: &str = "scene_select_live";
const CASE_SCENE_NAV: &str = "scene_select_navigation_live";
const CASE_OPTIONS: &str = "options_menu_live";
const CASE_HELP: &str = "help_menu_live";
const CASE_MUSIC: &str = "music_room_live";
const CASE_REPLAY_BROWSER: &str = "replay_browser_live";
const CASE_REPLAY_PLAYBACK: &str = "replay_playback_live";
const CASE_GAMEPLAY: &str = "gameplay_scene_start_live";
const CASE_CAPTURE: &str = "photo_capture_live";
const CASE_PAUSE: &str = "pause_menu_live";
const CASE_SCENE_SWITCH: &str = "scene_group_switch_live";
const CASE_RESULT: &str = "death_result_screen_live";
const CASE_RESULT_NAV: &str = "result_menu_navigation_live";
#[cfg(feature = "gl")]
const CASE_GL: &str = "gl_zink_fallback_live";
const CASE_AUDIO: &str = "live_audio_bgm_and_sfx";

struct ImageStats {
    non_black_pct: f64,
    mean_luma: f64,
    colors_sampled: usize,
}

struct Capture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    stats: ImageStats,
}

fn resolve_binary() -> Result<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe()
        && let Some(profile_dir) = exe.parent().and_then(Path::parent)
    {
        candidates.push(profile_dir.join("th095"));
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("target/debug/th095"));
    candidates.push(manifest.join("target/release/th095"));
    for candidate in &candidates {
        if candidate.is_file() {
            return Ok(candidate.clone());
        }
    }
    anyhow::bail!(
        "th095 binary not found (run `cargo build` or `cargo build --release` first; checked {:?})",
        candidates
    )
}

fn fresh_sandbox(assets_dir: &Path, tag: &str) -> Result<PathBuf> {
    let safe_tag: String = tag
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let sandbox = env::temp_dir().join(format!(
        "th095_verify_{}_{}",
        std::process::id(),
        safe_tag
    ));
    let _ = fs::remove_dir_all(&sandbox);
    fs::create_dir_all(sandbox.join("replay"))
        .with_context(|| format!("create sandbox {}", sandbox.display()))?;
    for entry in fs::read_dir(assets_dir)
        .with_context(|| format!("read assets dir {}", assets_dir.display()))?
    {
        let entry = entry.context("read asset entry")?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if matches!(
            name_text.as_ref(),
            "th095.cfg" | "scoreth095.dat" | "th095.log" | "replay" | "bestshot"
        ) {
            continue;
        }
        if !entry.file_type().context("asset file type")?.is_file() {
            continue;
        }
        let src = entry.path();
        let dst = sandbox.join(&name);
        if fs::hard_link(&src, &dst).is_err() && symlink(&src, &dst).is_err() {
            fs::copy(&src, &dst)
                .with_context(|| format!("copy asset {} into sandbox", src.display()))?;
        }
    }
    Ok(sandbox)
}

#[allow(clippy::too_many_arguments)]
fn run_case_in_sandbox(
    binary: &Path,
    name: &str,
    sandbox: &Path,
    dump_path: &Path,
    dump_at: u32,
    exit_after: u32,
    input: Option<&str>,
    extra_env: &[(&str, Option<&str>)],
) -> Result<(i32, String)> {
    if dump_path.exists() {
        let _ = fs::remove_file(dump_path);
    }
    let mut cmd = Command::new(binary);
    cmd.arg("--assets")
        .arg(sandbox)
        .current_dir(sandbox)
        .env("TH095_HEADLESS", "1")
        .env("TH095_FAST_FRAMES", "1")
        .env("TH095_NO_AUDIO", "1")
        .env("TH095_NO_GAMEPAD", "1")
        .env("TH095_SEED", "1")
        .env("TH095_DUMP_FRAME", dump_path)
        .env("TH095_DUMP_AT_FRAME", dump_at.to_string())
        .env("TH095_EXIT_AFTER_FRAMES", exit_after.to_string());
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        cmd.env("WAYLAND_DISPLAY", "wayland-0");
    }
    if env::var_os("XDG_RUNTIME_DIR").is_none() {
        cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
    }
    for key in [
        "TH095_SCRIPT_KEYS",
        "TH095_INPUT",
        "TH095_GROUP",
        "TH095_SCENE",
        "TH095_SHOT",
        "TH095_SHOT_SIZE",
        "TH095_TURBO",
        "TH095_SE_LOG",
    ] {
        cmd.env_remove(key);
    }
    if let Some(script) = input
        && !script.is_empty()
    {
        cmd.env("TH095_INPUT", script);
    }
    for &(key, value) in extra_env {
        match value {
            Some(value) => {
                cmd.env(key, value);
            }
            None => {
                cmd.env_remove(key);
            }
        }
    }
    let output = cmd
        .output()
        .with_context(|| format!("run {} for case {name}", binary.display()))?;
    let code = output.status.code().unwrap_or(-1);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!(
        "[{name}] exit={code} dump={} input={}",
        dump_path.display(),
        input.unwrap_or("")
    );
    if code != 0 {
        let tail: String = combined.chars().rev().take(1200).collect::<String>().chars().rev().collect();
        eprintln!("{tail}");
    }
    Ok((code, combined))
}

#[allow(clippy::too_many_arguments)]
fn run_case(
    binary: &Path,
    name: &str,
    assets_dir: &Path,
    dump_path: &Path,
    dump_at: u32,
    exit_after: u32,
    input: Option<&str>,
    extra_env: &[(&str, Option<&str>)],
) -> Result<Capture> {
    let sandbox = fresh_sandbox(assets_dir, name)?;
    let (code, log) = run_case_in_sandbox(
        binary, name, &sandbox, dump_path, dump_at, exit_after, input, extra_env,
    )?;
    ensure!(
        code == 0,
        "case {name} exited with {code}: {}",
        log.chars().rev().take(1000).collect::<String>().chars().rev().collect::<String>()
    );
    let capture = load_capture(dump_path)?;
    let _ = fs::remove_dir_all(&sandbox);
    Ok(capture)
}

fn image_stats(rgb: &[u8]) -> ImageStats {
    let pixels = rgb.as_chunks::<3>().0;
    let n_pixels = pixels.len().max(1);
    let mut non_black = 0usize;
    let mut luma_sum = 0u64;
    let mut colors = HashSet::new();
    for (index, px) in pixels.iter().enumerate() {
        let (r, g, b) = (px[0], px[1], px[2]);
        if r > 8 || g > 8 || b > 8 {
            non_black += 1;
        }
        luma_sum += (u64::from(r) * 299 + u64::from(g) * 587 + u64::from(b) * 114) / 1000;
        if index % 7 == 0 && colors.len() < 4096 {
            colors.insert(
                ((u32::from(r) >> 3) << 10)
                    | ((u32::from(g) >> 3) << 5)
                    | (u32::from(b) >> 3),
            );
        }
    }
    ImageStats {
        non_black_pct: 100.0 * non_black as f64 / n_pixels as f64,
        mean_luma: luma_sum as f64 / (n_pixels as f64 * 255.0),
        colors_sampled: colors.len(),
    }
}

fn load_capture(path: &Path) -> Result<Capture> {
    ensure!(path.is_file(), "missing capture {}", path.display());
    let image = image::open(path).with_context(|| format!("decode PNG {}", path.display()))?;
    let rgb_image = image.to_rgb8();
    let (width, height) = rgb_image.dimensions();
    let rgb = rgb_image.into_raw();
    let stats = image_stats(&rgb);
    Ok(Capture {
        width,
        height,
        rgb,
        stats,
    })
}

fn ensure_rich(capture: &Capture, label: &str) -> Result<()> {
    println!(
        "  {label}: {}x{}, non-black {:.1}%, mean luma {:.3}, {} sampled colors",
        capture.width,
        capture.height,
        capture.stats.non_black_pct,
        capture.stats.mean_luma,
        capture.stats.colors_sampled
    );
    ensure!(
        capture.width > 0 && capture.height > 0,
        "{label}: capture has zero dimensions"
    );
    ensure!(
        capture.stats.non_black_pct > 20.0,
        "{label}: frame looks blank (non-black {:.1}%)",
        capture.stats.non_black_pct
    );
    ensure!(
        capture.stats.mean_luma > 0.03,
        "{label}: frame is too dark (mean luma {:.3})",
        capture.stats.mean_luma
    );
    ensure!(
        capture.stats.colors_sampled > 30,
        "{label}: frame has too few sampled colors ({})",
        capture.stats.colors_sampled
    );
    Ok(())
}

fn diff_pct(a: &Capture, b: &Capture) -> f64 {
    if a.width != b.width || a.height != b.height || a.rgb.len() != b.rgb.len() {
        return 100.0;
    }
    let pixels_a = a.rgb.as_chunks::<3>().0;
    let pixels_b = b.rgb.as_chunks::<3>().0;
    let mut changed = 0usize;
    for (pa, pb) in pixels_a.iter().zip(pixels_b) {
        let delta = pa[0].abs_diff(pb[0]) as u16
            + pa[1].abs_diff(pb[1]) as u16
            + pa[2].abs_diff(pb[2]) as u16;
        if delta > 15 {
            changed += 1;
        }
    }
    100.0 * changed as f64 / pixels_a.len().max(1) as f64
}

fn ensure_diff(a: &Capture, b: &Capture, label: &str, min_pct: f64) -> Result<()> {
    let diff = diff_pct(a, b);
    println!("  {label}: {:.2}% pixels differ (required >= {:.1}%)", diff, min_pct);
    ensure!(
        diff >= min_pct,
        "{label}: images are too similar ({:.2}% < {:.1}%)",
        diff,
        min_pct
    );
    Ok(())
}

fn temp_png(name: &str) -> PathBuf {
    env::temp_dir().join(format!("th095_verify_{}_{name}.png", std::process::id()))
}

fn write_sample_replay(sandbox: &Path, assets_dir: &Path) -> Result<()> {
    let data = fs::read(assets_dir.join("th095.dat")).context("read th095.dat")?;
    let archive = Archive::parse(data).map_err(|e| anyhow::anyhow!("parse th095.dat: {e}"))?;
    let replay_bytes = archive
        .read("demo0.rpy")
        .map_err(|e| anyhow::anyhow!("read demo0.rpy: {e}"))?;
    ensure!(
        Replay::parse(&replay_bytes).is_some(),
        "archive demo0.rpy did not parse as a TH095 replay"
    );
    fs::write(sandbox.join("replay/th95_01.rpy"), replay_bytes)
        .context("write replay/th95_01.rpy")?;
    Ok(())
}

const TITLE_MENU_INPUT: &str = "50:0,1:32,50:0";
const SCENE_SELECT_INPUT: &str = "60:0,1:4096,100:0";
const SCENE_NAV_INPUT: &str = "60:0,1:4096,40:0,1:32,1:0,60:0";
const OPTIONS_INPUT: &str = "60:0,1:32,1:0,1:32,1:0,1:32,1:0,1:4096,80:0";
const HELP_INPUT: &str = "60:0,1:32,1:0,1:32,1:0,1:32,1:0,1:32,1:0,1:4096,80:0";
const MUSIC_INPUT: &str = "60:0,1:32,1:0,1:32,1:0,1:4096,80:0";
const REPLAY_BROWSER_INPUT: &str = "60:0,1:32,1:0,1:4096,100:0";
const REPLAY_PLAYBACK_INPUT: &str = "60:0,1:32,1:0,1:4096,100:0,1:4096,120:0";
const PAUSE_INPUT: &str = "100:0,1:8,40:0";
const CAPTURE_INPUT: &str = "60:0,180:80,160:3,30:1,1:2,1:0,120:0";
const RESULT_NAV_INPUT: &str = "1590:0,1:32,40:0";

fn run(assets_dir: &Path, binary: &Path) -> Result<()> {
    ensure!(
        assets_dir.join("th095.dat").is_file() && assets_dir.join("thbgm.dat").is_file(),
        "assets dir {} must contain th095.dat and thbgm.dat",
        assets_dir.display()
    );

    println!("[1/17] {CASE_TITLE}: Capturing title screen...");
    let title_png = temp_png("title");
    let title = run_case(binary, CASE_TITLE, assets_dir, &title_png, 90, 95, None, &[])?;
    ensure_rich(&title, "title")?;

    println!("[2/17] {CASE_TITLE_MENU}: Moving the title menu cursor...");
    let title_menu_png = temp_png("title_move");
    let title_menu = run_case(
        binary,
        CASE_TITLE_MENU,
        assets_dir,
        &title_menu_png,
        100,
        105,
        Some(TITLE_MENU_INPUT),
        &[],
    )?;
    ensure_rich(&title_menu, "title menu cursor")?;
    ensure_diff(&title, &title_menu, "title vs title menu cursor", 1.5)?;

    println!("[3/17] {CASE_SCENE_SELECT}: Opening Scene Select...");
    let select_png = temp_png("scene_select");
    let select = run_case(
        binary,
        CASE_SCENE_SELECT,
        assets_dir,
        &select_png,
        170,
        180,
        Some(SCENE_SELECT_INPUT),
        &[],
    )?;
    ensure_rich(&select, "scene select")?;
    ensure_diff(&title, &select, "title vs scene select", 10.0)?;

    println!("[4/17] {CASE_SCENE_NAV}: Moving Scene Select cursor...");
    let select_nav_png = temp_png("scene_select_nav");
    let select_nav = run_case(
        binary,
        CASE_SCENE_NAV,
        assets_dir,
        &select_nav_png,
        200,
        210,
        Some(SCENE_NAV_INPUT),
        &[],
    )?;
    ensure_rich(&select_nav, "scene select navigation")?;
    ensure_diff(&select, &select_nav, "scene select vs moved cursor", 1.5)?;

    println!("[5/17] {CASE_OPTIONS}: Opening Options...");
    let options_png = temp_png("options");
    let options = run_case(
        binary,
        CASE_OPTIONS,
        assets_dir,
        &options_png,
        180,
        190,
        Some(OPTIONS_INPUT),
        &[],
    )?;
    ensure_rich(&options, "options")?;
    ensure_diff(&select, &options, "scene select vs options", 5.0)?;

    println!("[6/17] {CASE_HELP}: Opening Help...");
    let help_png = temp_png("help");
    let help = run_case(
        binary,
        CASE_HELP,
        assets_dir,
        &help_png,
        180,
        190,
        Some(HELP_INPUT),
        &[],
    )?;
    ensure_rich(&help, "help")?;
    ensure_diff(&options, &help, "options vs help", 0.5)?;

    println!("[7/17] {CASE_MUSIC}: Opening Music Room...");
    let music_png = temp_png("music");
    let music = run_case(
        binary,
        CASE_MUSIC,
        assets_dir,
        &music_png,
        180,
        190,
        Some(MUSIC_INPUT),
        &[],
    )?;
    ensure_rich(&music, "music room")?;
    ensure_diff(&help, &music, "help vs music room", 0.5)?;

    println!("[8/17] {CASE_REPLAY_BROWSER}: Opening Replay browser...");
    let replay_browser_png = temp_png("replay_browser");
    let replay_browser = run_case(
        binary,
        CASE_REPLAY_BROWSER,
        assets_dir,
        &replay_browser_png,
        180,
        190,
        Some(REPLAY_BROWSER_INPUT),
        &[],
    )?;
    ensure_rich(&replay_browser, "replay browser")?;
    ensure_diff(&music, &replay_browser, "music room vs replay browser", 0.5)?;

    println!("[9/17] {CASE_REPLAY_PLAYBACK}: Playing an archive demo replay...");
    let replay_sandbox = fresh_sandbox(assets_dir, "replay_playback")?;
    write_sample_replay(&replay_sandbox, assets_dir)?;
    let replay_playback_png = temp_png("replay_playback");
    let (code, log) = run_case_in_sandbox(
        binary,
        CASE_REPLAY_PLAYBACK,
        &replay_sandbox,
        &replay_playback_png,
        300,
        305,
        Some(REPLAY_PLAYBACK_INPUT),
        &[("RUST_LOG", Some("info"))],
    )?;
    ensure!(
        code == 0,
        "replay playback exited with {code}: {}",
        log.chars().rev().take(1000).collect::<String>().chars().rev().collect::<String>()
    );
    ensure!(
        log.contains("scene loaded:"),
        "replay playback did not load a scene"
    );
    let replay_playback = load_capture(&replay_playback_png)?;
    ensure_rich(&replay_playback, "replay playback")?;
    ensure_diff(&replay_browser, &replay_playback, "replay browser vs playback", 10.0)?;
    let _ = fs::remove_dir_all(&replay_sandbox);

    println!("[10/17] {CASE_GAMEPLAY}: Starting scene 1-1 directly...");
    let gameplay_png = temp_png("gameplay");
    let gameplay = run_case(
        binary,
        CASE_GAMEPLAY,
        assets_dir,
        &gameplay_png,
        125,
        130,
        None,
        &[("TH095_GROUP", Some("0")), ("TH095_SCENE", Some("0"))],
    )?;
    ensure_rich(&gameplay, "gameplay scene start")?;
    ensure_diff(&title, &gameplay, "title vs gameplay", 10.0)?;

    println!("[11/17] {CASE_CAPTURE}: Scripted viewfinder charge and photo capture...");
    let capture_sandbox = fresh_sandbox(assets_dir, "capture")?;
    let capture_png = temp_png("capture");
    let (code, log) = run_case_in_sandbox(
        binary,
        CASE_CAPTURE,
        &capture_sandbox,
        &capture_png,
        595,
        600,
        Some(CAPTURE_INPUT),
        &[("TH095_GROUP", Some("0")), ("TH095_SCENE", Some("0"))],
    )?;
    ensure!(
        code == 0,
        "scripted capture exited with {code}: {}",
        log.chars().rev().take(1000).collect::<String>().chars().rev().collect::<String>()
    );
    let bestshot = capture_sandbox.join("bestshot/bs_01_1.dat");
    ensure!(
        bestshot.is_file() && fs::metadata(&bestshot).is_ok_and(|m| m.len() > 100),
        "scripted capture did not write a Best Shot file"
    );
    let capture = load_capture(&capture_png)?;
    ensure_rich(&capture, "photo capture")?;
    ensure_diff(&gameplay, &capture, "gameplay start vs capture", 5.0)?;
    let _ = fs::remove_dir_all(&capture_sandbox);

    println!("[12/17] {CASE_PAUSE}: Opening pause menu over gameplay...");
    let pause_png = temp_png("pause");
    let pause = run_case(
        binary,
        CASE_PAUSE,
        assets_dir,
        &pause_png,
        145,
        150,
        Some(PAUSE_INPUT),
        &[("TH095_GROUP", Some("0")), ("TH095_SCENE", Some("0"))],
    )?;
    ensure_rich(&pause, "pause menu")?;
    ensure_diff(&gameplay, &pause, "gameplay vs pause menu", 5.0)?;

    println!("[13/17] {CASE_SCENE_SWITCH}: Loading a different stage group...");
    let scene2_png = temp_png("scene_switch");
    let scene2 = run_case(
        binary,
        CASE_SCENE_SWITCH,
        assets_dir,
        &scene2_png,
        125,
        130,
        None,
        &[("TH095_GROUP", Some("1")), ("TH095_SCENE", Some("0"))],
    )?;
    ensure_rich(&scene2, "scene group switch")?;
    ensure_diff(&gameplay, &scene2, "scene 1-1 vs scene 2-1", 10.0)?;

    println!("[14/17] {CASE_RESULT}: Waiting for player death and failure result screen...");
    let result_png = temp_png("result");
    let (result, result_log) = {
        let sandbox = fresh_sandbox(assets_dir, "result")?;
        let (code, log) = run_case_in_sandbox(
            binary,
            CASE_RESULT,
            &sandbox,
            &result_png,
            1635,
            1640,
            None,
            &[
                ("TH095_GROUP", Some("0")),
                ("TH095_SCENE", Some("0")),
                ("RUST_LOG", Some("info")),
            ],
        )?;
        ensure!(code == 0, "failure result run exited with {code}");
        ensure!(
            log.contains("result screen entered"),
            "failure run did not enter the result screen"
        );
        let capture = load_capture(&result_png)?;
        let _ = fs::remove_dir_all(&sandbox);
        (capture, log)
    };
    let _ = result_log;
    ensure_rich(&result, "failure result screen")?;
    ensure_diff(&gameplay, &result, "gameplay vs failure result", 5.0)?;

    println!("[15/17] {CASE_RESULT_NAV}: Moving the failure result cursor...");
    let result_nav_png = temp_png("result_nav");
    let result_nav = run_case(
        binary,
        CASE_RESULT_NAV,
        assets_dir,
        &result_nav_png,
        1635,
        1640,
        Some(RESULT_NAV_INPUT),
        &[("TH095_GROUP", Some("0")), ("TH095_SCENE", Some("0"))],
    )?;
    ensure_rich(&result_nav, "failure result navigation")?;
    ensure_diff(&result, &result_nav, "result menu vs moved cursor", 0.5)?;

    #[cfg(feature = "gl")]
    {
        println!("[16/17] {CASE_GL}: Rendering title with the pure OpenGL/EGL backend...");
        let gl_png = temp_png("gl");
        let gl = run_case(binary, CASE_GL, assets_dir, &gl_png, 90, 95, None, &[])?;
        ensure_rich(&gl, "pure OpenGL/EGL title")?;
    }

    println!("[17/17] {CASE_AUDIO}: Audio-enabled title run with BGM and menu SE...");
    let audio_png = temp_png("audio");
    let audio_sandbox = fresh_sandbox(assets_dir, "audio")?;
    let (code, log) = run_case_in_sandbox(
        binary,
        CASE_AUDIO,
        &audio_sandbox,
        &audio_png,
        130,
        135,
        Some("50:0,1:32,1:0,50:0"),
        &[
            ("TH095_NO_AUDIO", None),
            ("TH095_SE_LOG", Some("1")),
            ("RUST_LOG", Some("info")),
        ],
    )?;
    ensure!(
        code == 0,
        "audio run exited with {code}: {}",
        log.chars().rev().take(1000).collect::<String>().chars().rev().collect::<String>()
    );
    ensure!(
        log.contains("audio: oxisound-pulse"),
        "live oxisound-pulse stream did not open"
    );
    ensure!(
        log.contains("audio: BGM "),
        "title BGM sample data was not loaded into the live mixer"
    );
    ensure!(
        log.contains("audio: SE "),
        "menu SE was not triggered on the live mixer"
    );
    ensure!(
        !log.contains("audio disabled") && !log.contains("audio error:"),
        "audio fell back or reported an error"
    );
    let audio = load_capture(&audio_png)?;
    ensure_rich(&audio, "audio-enabled title")?;
    ensure_diff(&title, &audio, "title vs audio-enabled title", 1.0)?;
    let _ = fs::remove_dir_all(&audio_sandbox);

    println!("All headless live-asset verifications passed.");
    Ok(())
}

fn main() -> ExitCode {
    let assets_dir = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| env::var_os("TH095_ASSETS_DIR").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/tmp/opencode/th095-assets"));
    match resolve_binary().and_then(|binary| {
        println!("Binary: {}", binary.display());
        println!("Assets: {}", assets_dir.display());
        run(&assets_dir, &binary)
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("verify_gameplay failed: {error:#}");
            ExitCode::FAILURE
        }
    }
}
