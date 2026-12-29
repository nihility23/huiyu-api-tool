//! 构建脚本：Windows DPI 清单 + `.ui` 变更监听。
//!
//! `#[view]` 宏在宏展开期读取 `.ui` 文本，rustc 的 dep-info 看不到这次隐式读取，
//! 因此这里显式把 `assets/ui` 下所有 `.ui` 声明为 `rerun-if-changed`，保证改界面后重编。

use std::path::{Path, PathBuf};

fn collect_ui(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_ui(&path, out);
        } else if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ui")) {
            out.push(path);
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo::rustc-check-cfg=cfg(hygui_embedded_assets)");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        println!("cargo:rustc-link-arg-bin=huiyu-api-tool=/SUBSYSTEM:WINDOWS");
        println!("cargo:rustc-link-arg-bin=huiyu-api-tool=/ENTRY:mainCRTStartup");
    }

    let ui_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/ui");
    println!("cargo:rerun-if-changed={}", ui_dir.display());
    let mut files = Vec::new();
    collect_ui(&ui_dir, &mut files);
    files.sort();
    for file in files {
        println!("cargo:rerun-if-changed={}", file.display());
    }
}
