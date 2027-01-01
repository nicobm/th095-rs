//! Embeds the git build identity used by `th095 --version` and checks the
//! build host for the Vulkan runtime required by the default feature set.
//!
//! Everything here is pure Rust: repository discovery/HEAD/dirty state comes
//! from `gix`, and the Vulkan runtime probe scans filesystem paths directly.
//! No `git`, `ldconfig`, or other external command is executed.

use std::path::{Path, PathBuf};

/// Reads `HEAD` and tracked-file dirtiness directly from the git repository.
/// Returns `(short_commit, dirty)`, or `None` outside a checkout/unborn HEAD.
fn git_identity(manifest_dir: &Path) -> Option<(String, bool)> {
    let repo = gix::open(manifest_dir).ok()?;
    let git_dir = repo.git_dir().to_path_buf();
    for path in [
        git_dir.join("HEAD"),
        git_dir.join("index"),
        git_dir.join("packed-refs"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    if let Ok(Some(name)) = repo.head_name() {
        println!("cargo:rerun-if-changed={}", git_dir.join(name.as_bstr().to_string()).display());
    }
    let id = repo.head_id().ok()?;
    let full = id.to_string();
    let commit: String = full.chars().take(7).collect();
    if commit.is_empty() {
        return None;
    }
    let dirty = repo.is_dirty().unwrap_or(false);
    Some((commit, dirty))
}

fn has_vulkan_loader() -> bool {
    let mut dirs: Vec<PathBuf> = vec![
        "/usr/lib".into(),
        "/usr/lib64".into(),
        "/lib".into(),
        "/lib64".into(),
        "/usr/local/lib".into(),
        "/usr/local/lib64".into(),
    ];
    if let Ok(arch) = std::env::var("CARGO_CFG_TARGET_ARCH") {
        for base in ["/usr/lib", "/usr/lib64", "/lib", "/lib64"] {
            dirs.push(format!("{base}/{arch}-linux-gnu").into());
        }
    }
    if let Ok(ld_path) = std::env::var("LD_LIBRARY_PATH") {
        dirs.extend(std::env::split_paths(&ld_path));
    }
    dirs.iter().any(|dir| {
        dir.join("libvulkan.so.1").exists() || dir.join("libvulkan.so").exists()
    })
}

fn has_vulkan_icd() -> bool {
    for key in ["VK_ICD_FILENAMES", "VK_DRIVER_FILES"] {
        if let Ok(value) = std::env::var(key)
            && value
                .split(':')
                .filter(|entry| !entry.is_empty())
                .any(|entry| Path::new(entry).is_file())
        {
            return true;
        }
    }
    let mut dirs: Vec<PathBuf> = vec![
        "/usr/share/vulkan/icd.d".into(),
        "/usr/local/share/vulkan/icd.d".into(),
        "/etc/vulkan/icd.d".into(),
    ];
    if let Ok(xdg_data) = std::env::var("XDG_DATA_DIRS") {
        dirs.extend(
            xdg_data
                .split(':')
                .filter(|entry| !entry.is_empty())
                .map(|entry| Path::new(entry).join("vulkan/icd.d")),
        );
    }
    dirs.iter().any(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry.path().extension().is_some_and(|ext| ext == "json")
            })
        })
    })
}

fn check_vulkan_feature() {
    let vulkan_feature = std::env::var_os("CARGO_FEATURE_VULKAN").is_some();
    let gl_feature = std::env::var_os("CARGO_FEATURE_GL").is_some();
    if !vulkan_feature || gl_feature {
        return;
    }
    let has_loader = has_vulkan_loader();
    let has_icd = has_vulkan_icd();
    if !has_loader || !has_icd {
        let missing = match (has_loader, has_icd) {
            (false, false) => "libvulkan and Vulkan ICD JSON",
            (false, true) => "libvulkan.so.1",
            (true, false) => "Vulkan ICD JSON",
            (true, true) => "Vulkan runtime",
        };
        println!(
            "cargo:warning=Vulkan runtime not detected on this build host ({missing} missing); \
             the default build compiles Vulkan only. Use \
             `cargo build --release --no-default-features --features gl` for the pure \
             OpenGL/EGL fallback."
        );
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=LD_LIBRARY_PATH");
    println!("cargo:rerun-if-env-changed=VK_ICD_FILENAMES");
    println!("cargo:rerun-if-env-changed=VK_DRIVER_FILES");
    println!("cargo:rerun-if-env-changed=XDG_DATA_DIRS");
    check_vulkan_feature();
    let commit = match git_identity(Path::new(env!("CARGO_MANIFEST_DIR"))) {
        Some((commit, dirty)) => {
            if dirty {
                format!("{commit}-dirty")
            } else {
                commit
            }
        }
        None => "unknown".to_owned(),
    };
    println!("cargo:rustc-env=TH095_GIT_COMMIT={commit}");
}
