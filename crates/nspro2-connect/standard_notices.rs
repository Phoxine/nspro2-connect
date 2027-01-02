use std::{
    env, fs,
    path::{Path, PathBuf},
};

const OVERRIDE: &str = "NSPRO2_STANDARD_NOTICES";

pub fn embed(out: &Path) {
    let mut notice = String::new();
    if cfg!(feature = "default") && cfg!(feature = "playback") && !cfg!(feature = "audio-probe") {
        println!("cargo:rerun-if-env-changed={OVERRIDE}");
        if let Some(path) = env::var_os(OVERRIDE) {
            let path = PathBuf::from(path);
            println!("cargo:rerun-if-changed={}", path.display());
            notice = fs::read_to_string(&path)
                .unwrap_or_else(|err| panic!("{OVERRIDE}: read {}: {err}", path.display()));
            assert!(has_content(&notice), "{OVERRIDE}: empty notice");
        } else {
            #[cfg(windows)]
            if env::var("TARGET").as_deref() == Ok("x86_64-pc-windows-msvc") {
                notice = cached_notice().unwrap_or_default();
            }
        }
    }
    let dest = out.join("standard-notices.txt");
    if fs::read(&dest).as_deref().ok() != Some(notice.as_bytes()) {
        fs::write(dest, notice).expect("Write standard notices to OUT_DIR");
    }
}

fn has_content(notice: &str) -> bool {
    !notice.trim_start_matches('\u{feff}').trim().is_empty()
}

#[cfg(windows)]
fn cached_notice() -> Option<String> {
    use std::{fmt::Write as _, process::Command};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cache = root.join("target/standard-notices");
    // Cargo treats a missing watched path as perpetually dirty. Watch the directory
    // so the first publication, replacement, and deletion all invalidate the build.
    fs::create_dir_all(&cache).ok()?;
    println!("cargo:rerun-if-changed={}", cache.display());
    let entries: Vec<_> = include_str!("../../scripts/standard-notice-inputs.txt")
        .lines()
        .collect();
    for path in &entries {
        println!("cargo:rerun-if-changed={}", root.join(path).display());
    }
    let bytes = fs::read_to_string(cache.join("playback-x64.cache")).ok()?;
    let (header, notice) = bytes.split_once("\n\n")?;
    let mut fields = header.lines();
    if fields.next()? != "nspro2-standard-notices-v1 default,playback x86_64-pc-windows-msvc" {
        return None;
    }
    let expected_rustc = fields.next()?;
    let expected_inputs = fields.next()?;
    let expected_notice = fields.next()?;
    if fields.next().is_some() || !has_content(notice) {
        return None;
    }
    let mut inputs = String::new();
    for path in entries {
        let data = fs::read(root.join(path)).ok()?;
        writeln!(inputs, "{path} {}", crate::sha256::digest(&data)?).ok()?;
    }
    if crate::sha256::digest(inputs.as_bytes())? != expected_inputs
        || crate::sha256::digest(notice.as_bytes())? != expected_notice
    {
        return None;
    }
    let rustc = Command::new(env::var_os("RUSTC")?)
        .arg("--version")
        .output()
        .ok()?;
    if !rustc.status.success()
        || std::str::from_utf8(&rustc.stdout).ok()?.trim_end() != expected_rustc
    {
        return None;
    }

    Some(notice.to_owned())
}
