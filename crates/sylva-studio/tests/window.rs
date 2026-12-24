//! The window, drawn into a file without a screen.

use std::process::Command;

/// A small plant in the mode with every field, at a detail level and in wind.
#[test]
fn the_window_shows_every_field() {
    let dir = std::env::temp_dir().join(format!("sylva_window_{}", std::process::id()));
    let picture = dir.join("fields.png");
    let args = ["--species", "amanita_mushroom", "--mode", "fields", "--level", "LOD1", "--wind", "9", "--snapshot"];
    let out = Command::new(env!("CARGO_BIN_EXE_sylva-studio")).args(args).arg(&picture).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(image::open(&picture).unwrap().width(), 2880);
    let _ = std::fs::remove_dir_all(&dir);
}
