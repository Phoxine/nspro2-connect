use std::{env, path::PathBuf, process::Command};

#[cfg(all(windows, feature = "offline-bundle"))]
#[path = "src/bundle_manifest.rs"]
mod bundle_manifest;

fn main() {
    #[cfg(all(windows, feature = "offline-bundle"))]
    {
        assert_eq!(env::var("TARGET").unwrap(), "x86_64-pc-windows-msvc");
        assert!(
            env::var("CARGO_CFG_TARGET_FEATURE")
                .unwrap()
                .split(',')
                .any(|f| f == "crt-static"),
            "Use the 07-B static CRT build instructions"
        );
        let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
        for tool in ["sign", "device"] {
            let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../nspro2-windows/native/{tool}.cpp"));
            println!("cargo:rerun-if-changed={}", source.display());
            let status = cc::windows_registry::find("x86_64-pc-windows-msvc", "cl.exe")
                .expect("Install MSVC x64 Build Tools")
                .current_dir(&out)
                .args([
                    "/nologo",
                    "/std:c++20",
                    "/EHsc",
                    "/MT",
                    "/O2",
                    "/utf-8",
                    "/guard:cf",
                ])
                .arg(source)
                .args(["/link", "/guard:cf", "/Brepro"])
                .status()
                .expect("Compile private driver maintenance helpers");
            assert!(status.success(), "Failed to compile {tool}");
        }
        for (source, hash) in bundle_manifest::INPUTS {
            let path = format!("../../target/{source}");
            println!("cargo:rerun-if-changed={path}");
            let data =
                std::fs::read(&path).unwrap_or_else(|e| panic!("Missing 07-B input {path}: {e}"));
            assert!(
                bundle_manifest::matches(&data, hash),
                "Unreviewed 07-B input {path}"
            );
            // Embed exactly the checked bytes, even if an input is later replaced.
            std::fs::write(
                out.join(std::path::Path::new(source).file_name().unwrap()),
                data,
            )
            .unwrap();
        }
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if !cfg!(feature = "offline-bundle")
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
    {
        const NOTICE_PATH: &str = "NSPRO2_STANDARD_NOTICES";
        println!("cargo:rerun-if-env-changed={NOTICE_PATH}");
        let notice = env::var_os(NOTICE_PATH).map_or_else(String::new, |path| {
            let path = PathBuf::from(path);
            println!("cargo:rerun-if-changed={}", path.display());
            let text = std::fs::read_to_string(&path).expect("Read standard release notices");
            assert!(!text.trim().is_empty(), "Empty standard release notices");
            text
        });
        std::fs::write(out.join("standard-notices.txt"), notice)
            .expect("Write standard release notices to OUT_DIR");
    }
    println!("cargo:rerun-if-changed=../../resources/icons");
    if env::var("TARGET").unwrap() != "x86_64-pc-windows-msvc" {
        return;
    }
    println!("cargo:rerun-if-env-changed=RC");
    let output = out.join("app.res");
    let compiler = env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| {
        // Cargo also runs outside a Visual Studio developer shell.
        env::var_os("ProgramFiles(x86)")
            .and_then(|root| {
                std::fs::read_dir(PathBuf::from(root).join("Windows Kits/10/bin")).ok()
            })
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path().join("x64/rc.exe"))
            .filter(|path| path.is_file())
            .max()
            .unwrap_or_else(|| "rc.exe".into())
    });
    let status = Command::new(compiler)
        .current_dir("../..")
        .args(["/nologo", "/fo"])
        .arg(&output)
        .arg("resources/icons/app.rc")
        .status()
        .expect("Install Windows SDK or set RC to the resource compiler path");
    assert!(status.success(), "Failed to compile application icons");
    println!(
        "cargo:rustc-link-arg-bin=nspro2-connect={}",
        output.display()
    );
}
