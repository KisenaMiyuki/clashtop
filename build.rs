//! Puts the commit clashtop was built from into `CLASHTOP_COMMIT`, so
//! `clashtop --version` says exactly which build a bug report came from.
//! Builds without git (a source tarball) leave it empty, and the version
//! is shown alone. A packager can set CLASHTOP_COMMIT themselves.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn main() {
    println!("cargo:rerun-if-env-changed=CLASHTOP_COMMIT");
    let commit = match std::env::var("CLASHTOP_COMMIT") {
        Ok(c) => c,
        Err(_) => {
            // rebuild when HEAD moves: a checkout changes HEAD, a commit
            // changes the branch's ref (loose or packed)
            if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
                let dir = Path::new(&dir);
                println!("cargo:rerun-if-changed={}", dir.join("HEAD").display());
                println!(
                    "cargo:rerun-if-changed={}",
                    dir.join("packed-refs").display()
                );
                if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"]) {
                    println!("cargo:rerun-if-changed={}", dir.join(r).display());
                }
            }
            git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_default()
        }
    };
    println!("cargo:rustc-env=CLASHTOP_COMMIT={commit}");
}
