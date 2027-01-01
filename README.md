# 東方文花帖　～ Shoot the Bullet. _(th095-rs)_

[![standard-readme compliant](https://img.shields.io/badge/readme%20style-standard-brightgreen.svg?style=flat-square)](https://github.com/RichardLitt/standard-readme)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Pure-Rust Wayland/Vulkan/OpenGL translation of 東方文花帖　～ Shoot the Bullet.

`th095-rs` is a pure safe-Rust translation of the C++ reconstruction
[`N0zoM1z0/th095`](https://github.com/N0zoM1z0/th095) for
**東方文花帖　～ Shoot the Bullet.** (Touhou 9.5). It targets Linux and
Wayland, renders with `wgpu` pure Vulkan by default (or pure OpenGL/EGL with
the `gl` feature), and plays audio through `oxisound-pulse` (native
PulseAudio/PipeWire protocol over a Unix socket, no `libpulse`). All repository
code, tests, build scripts and tools are safe Rust; build-time and runtime
native-library boundaries are documented in
[docs/DEPENDENCY_AUDIT.md](docs/DEPENDENCY_AUDIT.md).

The repository is named `th095-rs` while the Cargo package and binary are
named `th095`; the `-rs` suffix follows the other `th*-rs` ports, and `th095`
matches the original game executable.

## Table of Contents

- [Background](#background)
- [Install](#install)
- [Usage](#usage)
- [Gameplay and Port Scope](#gameplay-and-port-scope)
- [Development](#development)
- [Translation Ledger](#translation-ledger)
- [Verification Ledger](#verification-ledger)
- [Dependency Audit](#dependency-audit)
- [Credits](#credits)
- [Contributing](#contributing)
- [License](#license)

## Background

This repository contains the source code of a from-scratch Rust port of
TH095's engine. It contains **no game data**: you must supply your own legal
copy of the original game's files. The port targets Linux only, runs natively
on Wayland, and does not use `unsafe`, C/C++ glue, Python build scripts, or
external helper binaries.

The deterministic gameplay core (ECL virtual machine, enemy/bullet/laser/item
managers, camera and photo capture, stage rendering data, score and replay
formats) is separated from windowing, rendering, audio, and file I/O so it can
be driven deterministically and covered by unit tests.

## Install

### Dependencies

- Linux with a Wayland compositor
- A Vulkan-capable GPU and Vulkan loader/driver (`libvulkan.so.1`) for the
  default build, or an OpenGL 3 / Mesa Zink-capable GPU with EGL
  (`libEGL.so.1`) for the `gl` build
- A Wayland compositor (loaded through `winit` via dynamic `libwayland-client.so.0`
  and `libxkbcommon.so.0`; no link-time Wayland dependency)
- Rust 1.88+ (edition 2024; `gix` build-dependency requires 1.88)
- A PulseAudio or PipeWire-Pulse sound server for audio (`oxisound-pulse`
  speaks the native socket protocol directly; no `libpulse`)

### Build

The build is either pure Vulkan or pure OpenGL/EGL, never both:

```sh
# Pure Vulkan (default):
cargo build --release

# Pure OpenGL/EGL without Vulkan:
cargo build --release --no-default-features --features gl
```

The binary is written to `target/release/th095`.

The two Cargo features `vulkan` and `gl` are mutually exclusive; enabling both
fails at compile time, so `cargo build --release --features gl` (which would
keep `vulkan` active through the default features) is rejected. The default
`vulkan` build does not compile `glow` or `khronos-egl`, and the `gl` build
does not compile the `wgpu` Vulkan backend (`ash`).

At build time `build.rs` reads the git commit and dirty state directly from the
repository through the pure-Rust `gix` crate, and checks for a Vulkan loader and
ICD JSON by scanning standard paths (no `git` or `ldconfig` subprocesses are
executed). It warns with the exact pure-GL command when the default Vulkan-only
build is requested on a machine without Vulkan. Cargo resolves features before
`build.rs` runs, so `build.rs` cannot switch automatically from `vulkan` to
`gl`; it only detects and warns. That is why the two build commands above are
explicit. `--release` is recommended for playable performance.

### Pure-Rust Boundary and System Libraries

The repository contains only Rust source, Rust test/tool targets and Rust build
scripts; `#![forbid(unsafe_code)]` and the clippy `unwrap_used`/`panic` denies
remain enabled. The active dependency graph has no C/C++ build step and no
external helper command (`git`, `ldconfig`, `fc-list`, `fc-match`, `gsettings`,
`dbus-send` are not invoked). The remaining native boundary is dynamic system
loading inside released Rust crates: `winit`/`wayland-sys` load
`libwayland-client.so.0` via `dlopen`, `winit`/`xkbcommon-dl` loads
`libxkbcommon.so.0`, and `wgpu`/`ash` (or `khronos-egl` in the `gl` build) loads
the Vulkan loader (or EGL/GLES driver). The linked ELF dependency list is only
the standard Rust/Linux runtime (`libc`, `libm`, `libgcc_s`, `ld-linux`). See
[docs/DEPENDENCY_AUDIT.md](docs/DEPENDENCY_AUDIT.md) for the full audit and the
separate high-effort plan to remove `winit`/`wgpu`/Vulkan/EGL and the dynamic
Wayland/XKB libraries.

### Game Assets

Place your original game data in a folder containing `th095.dat` and,
optionally, `thbgm.dat` (plus `th095.cfg` / `scoreth095.dat` if you want to
keep existing saves). The game also accepts a `.zip` archive through the
installer:

```sh
# Install the binary, assets and a desktop entry into ~/.local (no sudo)
cargo run --release --bin th095 -- install /path/to/th095-assets.zip

# Or verify a folder/archive without writing anything
cargo run --release --bin th095 -- verify /path/to/th095-assets
```

You can also run directly from an extracted folder:

```sh
./target/release/th095 --assets /path/to/extracted-th095
# or
TH095_ASSETS_DIR=/path/to/extracted-th095 ./target/release/th095
```

The game searches, in order: `--assets`, `TH095_ASSETS_DIR`, `TH095_DIR`,
the installed data directory (`~/.local/share/th095-rs`), then the current
directory.

## Usage

### CLI

```sh
th095 [--assets <DIR>]
th095 install <DIR_OR_ZIP>
th095 verify <DIR_OR_ZIP>
th095 --version
th095 --help
```

Without a scene override the game opens on the title menu: **Start Game**
leads to Scene Select, **Replay** opens the replay browser for numbered replay
slots and `th95_udXXXX.rpy` recordings, **Music Room** shows `musiccmt.txt`
titles/comments and plays the `thbgm.fmt` tracks, **Options** configures
photo/aim/menu gamepad bindings, window mode and BGM/SFX volume, **Help** opens
the original `help_XX.anm` pages, and **Quit** exits. Leaving the title menu
idle cycles through the bundled `demo0.rpy`–`demo2.rpy` attract replays. Use
the arrow keys to navigate, `Enter` / `Z` to confirm, and `Esc` / `X` to go
back. During gameplay
`Esc` opens the pause menu (Resume, Retry, Quit to Title); on player death or
completing the photo quota the result screen shows the original failure/success
menu (retry, next scene, return to scene select, save replay) with score,
high-score, total-score and slow-rate statistics on completion. Progress, best
scores, Best Shot files, `th095.cfg` and recorded replays (saved to numbered
`replay/th95_XX.rpy` slots) are stored under the game folder.

### Controls

The original control layout is supported, along with convenient WASD/J/K/L
aliases:

| Action | Keys |
| --- | --- |
| Move Aya / move viewfinder | Arrow keys / Numpad, `W` `A` `S` `D` |
| Aim / focus (hold) | `X`, `K`, Right Shift / Left Shift |
| Photo / shutter | `Z`, `J` |
| Aim + focus modifier | `Shift` (or `L`) |
| Skip | `Ctrl`, `I` |
| Menu / cancel | `Esc` |
| Confirm | `Enter` / Numpad Enter |

Photo capture works as in the original: hold aim + photo to charge the
viewfinder, release aim while holding photo to enter the capture phase, then
release photo to take the shot. Hold the viewfinder on enemies, bullets, and
lasers to compose the photo and earn score.

### Developer and Verification Switches

Environment variables (all optional):

| Variable | Purpose |
| --- | --- |
| `TH095_ASSETS_DIR`, `TH095_DIR` | Override the game asset folder |
| `TH095_GROUP`, `TH095_SCENE` | Start directly in a scene (0-based group/scene) |
| `TH095_INPUT` | Scripted input, e.g. `260:3,8:2,1:0` (frames:mask pairs) |
| `TH095_SCRIPT_KEYS` | Frame-range key script for automated gameplay checks |
| `TH095_SEED` | Override the RNG seed |
| `TH095_HEADLESS` | Create a hidden window for automated runs |
| `TH095_FAST_FRAMES`, `TH095_TURBO` | Fixed-step / multi-frame timing |
| `TH095_EXIT_AFTER_FRAMES` | Quit after N frames |
| `TH095_DUMP_FRAME`, `TH095_DUMP_AT_FRAME` | Save a PNG of the frame |
| `TH095_SHOT`, `TH095_SHOT_SIZE` | Save a screenshot at frame N / resize |
| `TH095_NO_AUDIO` | Disable audio output |
| `TH095_NO_GAMEPAD` | Disable joystick scanning |

For example, a scripted windowed capture run:

```sh
TH095_FAST_FRAMES=1 TH095_EXIT_AFTER_FRAMES=300 \
TH095_GROUP=0 TH095_SCENE=0 TH095_INPUT="220:3,8:2,1:0,60:0" TH095_NO_AUDIO=1 \
TH095_DUMP_FRAME=/tmp/th095.png TH095_DUMP_AT_FRAME=245 \
./target/release/th095 --assets /path/to/extracted-th095
```

## Gameplay and Port Scope

Implemented in Rust:

- Pure safe-Rust (`#![forbid(unsafe_code)]`) implementation with no C/C++
  source or build step in the repository.
- Direct launch with Wayland window handling (`winit`, dynamically loading the
  system Wayland/XKB libraries), wgpu pure Vulkan or pure OpenGL/EGL renderer
  (fixed at build time, dynamically loading the system GPU loader) and pure-Rust
  `oxisound-pulse` SE/BGM playback.
- TH095 archive, CRYPT/LZSS, ANM (v4), THTX, `.std` stage, `.sht`, ECL,
  score/save, `thbgm.fmt` and replay container parsers.
- TH095 ECL engine (`PhotoEclManager`, all opcode families, extended
  callbacks, subroutines, child contexts and interpolation slots).
- Enemy timelines, enemy ANM/state machines, bullets (transform programs,
  capture and despawning), lasers, items, player movement and camera.
- Photo camera viewfinder tracking, focus charge, capture sequence, score
  breakdown, best-shot recording, photo stage slots, countdown HUD, screen
  effects and stage/animation rendering.
- Replay input history and RNG-compatible gameplay simulation.
- Title menu, scene select, music room, replay browser/playback, options
  (BGM/SFX volume), help, pause menu and result screen, with score, Best Shot,
  replay and configuration persistence.

The window uses `winit`'s Rust fallback client-side decorations (the optional
`sctk-adwaita`/fontconfig title-bar path was removed, so no fontconfig
tools are invoked). The title screen, scene select, music room, replay browser,
options and help pages use the original `title.anm` artwork, scripts and `title_v.anm` version
badge, with the original `mission.msg` mission text, `mission*.anm` cards,
`fc*.anm` portraits, `bestshot/bs_*.dat` previews, `musiccmt.txt` track
comments and `help_XX.anm` pages. The pause and result menus use the original
`pause.anm` capture, title and option scripts, including the numbered replay
slot selector, replay-name entry keyboard and the success-result photo carousel
with `S`-key Best Shot overwrite. Title attract playback rotates the bundled
`demo0.rpy`–`demo2.rpy` replays after idle time. Pause/result backgrounds copy
the playfield through the original 128×128 point downscale, and replay playback
shows the stored FPS sample. Setting `TH095_GROUP` and `TH095_SCENE` still
launches a scene directly.

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo run --release --example verify_gameplay -- /path/to/th095-assets
```

Run the same checks with `--no-default-features --features gl` to verify the
pure OpenGL/EGL build; the live GL scenario runs only in that build.

The code is organised as:

- `src/core/` — deterministic gameplay (no window, GPU, audio device or
  filesystem access) and the central `PhotoWorld` loop.
- `src/formats/` — archive, checksum, crypto, compression, ANM, ECL, stage,
  shot, config, score and replay formats.
- `src/render/`, `src/out/` — wgpu pure Vulkan/OpenGL/EGL renderer and recorder
  draw list.
- `src/audio/` — `oxisound-pulse` mixer, WAV parsing and sound queues.
- `src/platform.rs`, `src/joystick.rs`, `src/app.rs` — Wayland window, input,
  frame pacing and application loop.
- `tools/bin/datdump.rs` — inspect and extract `th095.dat` entries.

## Translation Ledger

The generated coverage and verification ledger is documented in
[docs/TRANSLATION_LEDGER.md](docs/TRANSLATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin port-ledger` from the C++ authored
function snapshot and the Rust module ledger. The bundled snapshot is
validated against a local reference checkout with
`port-ledger --reference /path/to/th095 --check` and can be regenerated with
`port-ledger --reference /path/to/th095 --update-snapshot`.

<!-- PORT-LEDGER:START -->
| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 698 / 698 (100.00%) | 339,243 / 339,243 (100.00%) |
| Rust implementation present (verified + ported + partial) | 698 / 698 (100.00%) | 339,243 / 339,243 (100.00%) |
| Rust verified by module tests | 698 / 698 (100.00%) | 339,243 / 339,243 (100.00%) |
| Rust ported (not unit-verified per module) | 0 / 698 (0.00%) | 0 / 339,243 (0.00%) |
| Rust partial / approximate | 0 / 698 (0.00%) | 0 / 339,243 (0.00%) |
| Excluded (debug-only C++ code) | 0 / 698 (0.00%) | 0 / 339,243 (0.00%) |
<!-- PORT-LEDGER:END -->

## Verification Ledger

The generated verification coverage ledger is documented in
[docs/VERIFICATION_LEDGER.md](docs/VERIFICATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin verify-ledger` from Rust test evidence,
required headless and live-asset scenario rows and repository guardrails.

<!-- VERIFY-LEDGER:START -->
| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 38 | 38 | 100.00% |
| Headless scenarios | 29 | 29 | 100.00% |
| Live-asset scenarios | 17 | 17 | 100.00% |
| All required scenarios | 46 | 46 | 100.00% |
| Engineering guardrails | 3 | 3 | 100.00% |
<!-- VERIFY-LEDGER:END -->

## Dependency Audit

The dependency audit in [docs/DEPENDENCY_AUDIT.md](docs/DEPENDENCY_AUDIT.md)
records the before/after classification of non-Rust build/runtime components.
Low/medium-effort removals already applied: external `git`, `ldconfig`,
`fc-list`, `fc-match`, `gsettings` and `dbus-send` invocations are gone, the
`wayland-csd-adwaita` feature (and `sctk-adwaita`/`tiny-skia`) is removed, and
the build identity now comes from the pure-Rust `gix` crate.

Remaining high-effort boundary (not removed in that change): `winit`, `wgpu`,
Vulkan/EGL loading, dynamic `libwayland-client.so.0` and
`libxkbcommon.so.0`, and the pure-Rust FFI wrapper crates (`ash`, `dlib`,
`libloading`, `wayland-sys`, `xkbcommon-dl`, `khronos-egl` behind `gl`).
This repository therefore does **not** claim a full pure-Rust runtime; the
separate plan in the audit document covers a CPU framebuffer renderer plus
direct `wl_shm`/evdev input to reach that goal.

## Credits

Thanks to [N0zoM1z0](https://github.com/N0zoM1z0) for the
[`th095`](https://github.com/N0zoM1z0/th095) C++ reconstruction, which served
as the reference for this Rust translation. The generic renderer, audio,
platform and format infrastructure was adapted from the MIT-licensed
`th10-rs` port.

## Contributing

Questions and bug reports can be filed in the
[issue tracker](https://github.com/nicobm/th095-rs/issues). Pull requests are
welcome. Please keep the deterministic core free of platform I/O, add tests
for behaviour changes, and run `cargo test` and
`cargo clippy --all-targets -- -D warnings` before submitting.

## License

[MIT](LICENSE) © contributors.

MIT License

Copyright (c) contributors

This is an unofficial fan translation. **東方文花帖　～ Shoot the Bullet.**
and its assets are the property of their respective rights holders. No
original game data is included in this repository.
