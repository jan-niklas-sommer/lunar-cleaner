//! E191 compile-time provenance. No runtime manifest, current directory, invite or env override.
use std::{path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
fn valid_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn track_git_path(name: &str) {
    if let Some(path) = git(&["rev-parse", "--git-path", name]) {
        if Path::new(&path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}
fn main() {
    // Shared CARGO_TARGET_DIR and detached/worktree checkouts must not reuse
    // a previous commit label. Track the worktree HEAD, index and actual ref.
    for path in ["build.rs", "Cargo.toml", "Cargo.lock", "src", "assets"] {
        println!("cargo:rerun-if-changed={path}");
    }
    for name in ["HEAD", "index", "packed-refs"] {
        track_git_path(name);
    }
    if let Some(reference) = git(&["symbolic-ref", "-q", "HEAD"]) {
        track_git_path(&reference);
    }
    let head = git(&["rev-parse", "--verify", "HEAD"]).filter(|s| valid_commit(s));
    // If git is absent, source archive build remains usable but cannot falsely
    // claim a release commit. Dirty/undetermined checkout is not clean release.
    let clean = head.is_some()
        && git(&["status", "--porcelain=v1", "--untracked-files=normal"])
            .is_some_and(|s| s.is_empty());
    println!(
        "cargo:rustc-env=EISPLANET_SOURCE_COMMIT={}",
        head.as_deref().unwrap_or("unknown")
    );
    println!(
        "cargo:rustc-env=EISPLANET_SOURCE_CLEAN={}",
        if clean { "yes" } else { "no" }
    );
}
