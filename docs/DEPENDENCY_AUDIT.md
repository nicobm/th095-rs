# Dependency and runtime audit

This document records what in `th095-rs` is not "100% Rust" at the build or
runtime boundary, what was removed in the low/medium-effort cleanup, and what
remains as a deliberate high-effort boundary. It describes the default Vulkan
build unless noted; the optional `gl` build swaps the GPU loader details below.

## Ground rules kept

- Repository source, tests, tools and build scripts are Rust only (`.rs`),
  with `#![forbid(unsafe_code)]` and the existing clippy `unwrap_used`/`panic`
  denies.
- No C/C++ source, assembler, Python/JS/shell scripts, vendoring, `vendor/`
  directory, `[patch]` crate forks or copied third-party code were added.
- `build.rs` and `src/` invoke no external helper command. The only
  `Command::new` left in the repository is `tools/verify_gameplay.rs`, which
  launches the compiled `th095` binary itself as the live-asset test harness.
- Input/localization data and documentation (`.md`, `.tsv`, `.csv`, `.svg`)
  are not language dependencies of the executable.

## 1. Build-time audit

### Removed or replaced

| Before | Evidence | Action | Effort |
| --- | --- | --- | --- |
| `git rev-parse` / `git symbolic-ref` / `git status` in `build.rs` | `Command::new("git")` in `build.rs` | Replaced by pure-Rust `gix` build-dependency (minimal features `status`, `sha1`), reading HEAD, index and tracked dirtiness directly | low |
| `ldconfig -p` in `build.rs` | `Command::new("ldconfig")` in `build.rs` | Replaced by direct `std::fs`/`Path` scanning of standard Linux library directories plus `LD_LIBRARY_PATH` | low |
| `fc-list` in `src/platform/csd_font.rs` | `Command::new("fc-list")` | Removed together with the csd font setup module | low |
| `sctk-adwaita`/`winit` `wayland-csd-adwaita` feature | `sctk-adwaita` crate, `fc-match`, `gsettings`, `dbus-send` subprocesses inside `sctk-adwaita` | Removed the `wayland-csd-adwaita` feature from `winit`; winit now uses its pure-Rust `sctk` fallback frame. This dropped `sctk-adwaita`, `tiny-skia`, `tiny-skia-path`, `arrayref`, `arrayvec` from the active tree | low |
| `th095` self re-exec with `FONTCONFIG_FILE` | `Command::new(exe)` in `src/bin/th095.rs` | Removed with the csd font module | low |

### Present in `Cargo.lock` but not compiled/executed

- `glow`, `khronos-egl` and related GL-only crates are resolved in
  `Cargo.lock` for the optional `gl` feature, but are not in the default
  Vulkan build's active cargo graph (`cargo tree -i glow` / `-i khronos-egl`
  report no matching package in the default feature set).
- Cross-platform target dependencies for Windows, macOS, Android and wasm
  (for example `windows-*`, `objc2-*`, `android-activity`, `js-sys`) remain in
  the lockfile because Cargo resolves them for all targets, but they are not
  built on Linux.

### Remaining build dependencies and whether they execute C/pkg-config

| Crate / build script | Active path | Executed? | Classification / reason it remains | Effort |
| --- | --- | --- | --- | --- |
| `cc` crate + `wayland-backend/build.rs` | `winit` -> `wayland-backend` (build-dependency always compiled) | `cc::Build` only compiles `src/sys/client_impl/log_shim.c` when feature `log` is enabled. `cargo tree -e features -i wayland-backend` shows features `default`, `client_system`, `dlopen`; **`log` is not enabled**, so no C file is compiled and no `cc` compiler process is invoked. | Transitive build-dependency of `winit`'s Wayland backend; cannot be removed without replacing `winit` (high effort plan below) | high |
| `pkg-config` crate + `wayland-sys/build.rs` | `winit` -> `wayland-backend/client_system` -> `wayland-sys/client` (build-dependency) | `wayland-sys/build.rs` returns before calling `Config::new()` when feature `dlopen` is set. `winit`'s `wayland-dlopen` enables it, so **no `pkg-config` binary or library probe runs**; the helper crate is still compiled as a build-dependency. | Transitive build-dependency of `wayland-sys`; cannot be removed without replacing `winit` | high |
| `gix` (new) | `th095` build-dependency | Pure-Rust Git reader; no `build.rs` C compilation, no external `git` process, no `pkg-config`/`cc`. | Replaces `build.rs` git subprocesses; 100% Rust | low |
| `wayland-scanner`, `bytemuck_derive`, `thiserror-impl`, proc-macro crates | active tree | Rust proc-macros/build scripts, no C. | Pure Rust | — |
| `ash/build.rs`, `khronos-egl/build.rs` | Vulkan (`ash`) or optional `gl` (`khronos-egl`) | `ash/build.rs` links Vulkan only with its optional `linked` feature (not enabled; it uses runtime loading). `khronos-egl/build.rs` probes EGL only with `static` (not enabled; dynamic loading). | Pure-Rust build scripts, no active C compile/link step | — |

Build-script evidence: `target/debug/build/wayland-backend/*/run/stdout` is empty
and contains no `cargo:rustc-link-lib`/`-l` output; no C object files for
`log_shim_client`/`log_shim_server` are produced. `wayland-sys` build output is
also empty because of the `dlopen` early return.

## 2. Runtime native-library audit

`ldd target/release/th095` lists only the standard Rust/Linux runtime:

```
linux-vdso.so.1
libgcc_s.so.1
libm.so.6
libc.so.6
/lib64/ld-linux-x86-64.so.2
```

Everything else is loaded dynamically at run time by third-party Rust crates:

| Dynamically loaded library | Loader crate / code | Why present | Removable today? | Effort |
| --- | --- | --- | --- | --- |
| `libwayland-client.so.0` | `winit` -> `wayland-backend/client_system` -> `wayland-sys/client` (`dlib` dlopen) | Wayland protocol transport for the window/input event loop | No low/medium safe replacement inside `winit`; requires replacing `winit` with a direct `wayland-client`/`wayland-backend` Rust backend or custom Wayland client | high |
| `libxkbcommon.so.0` | `winit` -> `xkbcommon-dl` (`dlib` dlopen) | Keyboard keymap translation in winit | Requires direct evdev/keycode input or a pure-Rust keymap parser (xkbcommon-rs family) and replacing winit keyboard handling | high |
| `libvulkan.so.1` (+ GPU ICD driver) | default `wgpu` -> `wgpu-hal/vulkan` -> `ash` loaded entry (`libloading`) | Vulkan rendering | Requires CPU framebuffer renderer in pure Rust or a different pure-Rust GPU API; not available as low-effort swap | high |
| `libEGL.so.1` + GLES/GL driver | optional `gl` build -> `wgpu-hal/gles` -> `khronos-egl` dynamic + glow | OpenGL/EGL fallback rendering | Same high-effort render rewrite as above | high |
| `librenderdoc.so` (optional debug hook) | `wgpu-hal` `auxil/renderdoc.rs` via `libloading` | Only opened when RenderDoc capture is requested / already loaded (`RTLD_NOLOAD` probe); not a normal startup dependency | Can be dropped only with a wgpu feature change upstream; not loaded in normal runs | low-impact/high-upstream |
| PulseAudio/PipeWire | `oxisound-pulse` + `pulseaudio` crate (pure Rust) | Native protocol over Unix socket `$XDG_RUNTIME_DIR/pulse/native` | Already pure Rust; no `libpulse`/ALSA library is loaded | — |

Audio is already 100% Rust at the library boundary: `oxisound-pulse` uses the
pure-Rust `pulseaudio` protocol crate and never opens `libpulse.so`.

### Pure-Rust crates that wrap FFI / dlopen internally

These crates are Rust code but intentionally declare FFI or load system
libraries; they are not "C built in this repository" but do cross the native
boundary:

- `wayland-sys` (FFI declarations + `dlib::dlopen` for libwayland-client when
  `dlopen` feature is on)
- `xkbcommon-dl` (FFI declarations + `dlib::dlopen` for libxkbcommon)
- `dlib` (safe wrapper around `dlopen`/`dlsym` using Rust `libc` link)
- `ash` (Vulkan FFI bindings, `libloading` for the Vulkan entry point)
- `khronos-egl` / `glow` (optional `gl` feature; EGL/GL FFI via dynamic loading)
- `libloading` (dynamic library loader used by `ash`/wgpu; `dlib` is separate)
- `wgpu`/`wgpu-hal`/`wgpu-core`/`naga` (Rust GPU abstraction; runtime loads
  Vulkan or EGL/GLES)
- `winit` (Rust windowing; runtime loads Wayland + XKB through the crates
  above)

## 3. External process audit

After the changes, repository code contains no external helper invocations:

- `build.rs`: pure `gix` + `std::fs` path scan; no `git`/`ldconfig`.
- `src/bin/th095.rs`: no `Command::new`; no fontconfig re-exec.
- `src/platform/csd_font.rs`: deleted (previously invoked `fc-list`).
- Removed `sctk-adwaita` dependency (previously its code invoked `gsettings`,
  `dbus-send` and `fc-match`).
- `tools/verify_gameplay.rs`: `Command::new(binary)` only executes this
  repository's own compiled `th095` binary to drive the live-asset headless
  verification cases. It is a Rust test harness self-invocation, not an
  external tool written in another language.
- No `gsettings`, `dbus-send`, `fc-list`, `fc-match`, `ldconfig` or `git`
  calls remain in `src/`, `tools/` or `build.rs`.

## 4. High-effort plan: zero C libraries beyond the Rust/Linux runtime

This is intentionally **not** part of the current change. It requires a
renderer and platform rewrite while keeping safe Rust.

1. **Render by CPU to an RGBA framebuffer.** Replace the `wgpu` command
   encoder path in `src/render/gfx.rs` with a deterministic safe-Rust software
   rasterizer over `src/out/drawlist.rs` (`DrawCmd` quads, textures, scissor,
   alpha/add blending, linear/nearest sampling, vertex fog, photo blend modes,
   text/surface copies). Keep the existing 640x480 frame abstraction and
   PNG/BMP capture; add golden pixel tests over representative draw lists and
   real-asset frames. Remove `wgpu`, `naga`, `ash`, `gpu-allocator`,
   `khronos-egl`, `glow`, `renderdoc-sys` and the `vulkan`/`gl` feature split
   after parity is verified.
2. **Present through `wl_shm` with the Rust Wayland backend.** Replace `winit`
   with direct `wayland-client`/`wayland-backend` configured without
   `client_system`, using `wayland-backend`'s pure-Rust `rs` backend plus
   `sctk`/`calloop` (or a small Rust event loop) to create the `xdg_toplevel`,
   shared-memory buffers and `wl_shm` frame callbacks. This removes
   `libwayland-client.so.0` and `wayland-sys`/`dlib` from the runtime. The
   `wayland-csd` fallback frame stays Rust-only (already no sctk-adwaita).
3. **Read input from evdev/keycodes.** Read `/dev/input/event*` evdev key events
   (same Rust-only `/dev/input` approach already used by `src/joystick.rs` for
   pads) and map Linux keycodes through the existing `src/platform/keymap.rs`
   table. This removes `libxkbcommon.so.0` and `xkbcommon-dl`; no keyboard
   layout translation beyond the game's fixed keycodes is required.
4. **Drop GPU dependencies/features.** Remove the `platform`, `vulkan` and `gl`
   Cargo features and their crates; keep a headless/offscreen path that renders
   the same RGBA frame without a compositor for tests.
5. **Headless visual validation.** Keep `tools/verify_gameplay.rs` scenarios
   but capture the CPU framebuffer directly (no GPU/Wayland dependency for the
   core frame assertions), add deterministic golden-hash/pixel-diff unit tests
   for every `DrawCmd` mode and text/surface path, and keep a separate optional
   Wayland smoke test for the `wl_shm` presenter when `WAYLAND_DISPLAY` is
   available. Compare before/after CPU frames against the current wgpu captures
   on the real-asset sandbox before deleting the old renderer.

After that plan the only linked runtime libraries would be the standard
Rust/Linux runtime (`libc`, `libm`, `libgcc_s`, `ld-linux`), with no
`winit`/`wgpu`/Vulkan/EGL or dynamic Wayland/XKB libraries.
