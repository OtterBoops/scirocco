use std::path::{Path, PathBuf};

// tauri-build refuses to run while a configured externalBin is missing, and it
// copies each one over target/<profile>/ so keep a real build when one exists.
const SIDECARS: [&str; 2] = ["scirocco-service", "scirocco-cli"];
const REAL_MIN_BYTES: u64 = 64 * 1024;

fn file_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn exe_ext() -> &'static str {
    if cfg!(windows) {
        ".exe"
    } else {
        ""
    }
}

fn stage(name: &str) {
    let triple = match std::env::var("TARGET") {
        Ok(value) => value,
        Err(_) => return,
    };

    let suffix = exe_ext();
    let target = PathBuf::from("binaries").join(format!("{name}-{triple}{suffix}"));
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let built = Path::new("target")
        .join(profile)
        .join(format!("{name}{suffix}"));

    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    if file_len(&built) >= REAL_MIN_BYTES {
        let _ = std::fs::copy(&built, &target);
        return;
    }

    if file_len(&target) >= REAL_MIN_BYTES {
        return;
    }

    let _ = std::fs::write(
        &target,
        format!("{name} placeholder: run scripts/stage-service.mjs"),
    );
}

fn main() {
    for name in SIDECARS {
        stage(name);
    }
    tauri_build::build()
}
