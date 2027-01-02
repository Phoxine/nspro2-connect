use nspro2_core::controller::{Config, Layout};
use std::{env, ffi::OsString, process::ExitCode};

#[cfg(all(windows, target_arch = "x86_64"))]
mod app;
#[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
mod bundle_manifest;
#[cfg(all(windows, target_arch = "x86_64"))]
mod gui;
#[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
mod offline;
#[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
mod sha256;
#[cfg(all(windows, target_arch = "x86_64", feature = "playback"))]
use bluetooth::playback;
#[cfg(all(windows, target_arch = "x86_64"))]
use nspro2_windows::{bluetooth, keyboard, virtual_gamepad};
#[cfg(not(feature = "offline-bundle"))]
const USAGE: &str = "Usage: nspro2-connect --version | connect --reviewed-dll <absolute path to WinUHidDevs.dll> [--layout position|name] [--map SOURCE=xbox:BUTTON|key:KEY|off]... [--capture-key KEY] [--rumble off|probe|game]";
#[cfg(feature = "offline-bundle")]
const USAGE: &str = "Usage: nspro2-connect --version | driver preview | driver verify | driver manage | offline preview | offline notices | offline verify | offline stage --confirm | offline remove --confirm | connect [--layout position|name] [--map SOURCE=xbox:BUTTON|key:KEY|off]... [--capture-key KEY] [--rumble off|probe|game]";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Rumble {
    Off,
    Probe,
    #[default]
    Game,
}

fn parse_options(args: &[OsString]) -> Result<(Config, Rumble), String> {
    let mut config = Config::default();
    let mut layout = None;
    let mut rumble = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .and_then(|v| v.to_str())
            .ok_or("Missing or invalid option value")?;
        match flag.to_str() {
            Some("--layout") if layout.is_none() => {
                layout = Some(match value {
                    "position" => Layout::Position,
                    "name" => Layout::Name,
                    _ => return Err("Unknown layout".into()),
                })
            }
            Some("--map") => config.set(value)?,
            Some("--capture-key") => config.set_capture_key(value)?,
            Some("--rumble") if rumble.is_none() => {
                rumble = Some(match value {
                    "off" => Rumble::Off,
                    "probe" => Rumble::Probe,
                    "game" => Rumble::Game,
                    _ => return Err("Unknown rumble mode".into()),
                })
            }
            _ => return Err("Unknown or repeated option".into()),
        }
    }
    config.layout = layout.unwrap_or_default();
    Ok((config, rumble.unwrap_or_default()))
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    #[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
    let args = if args.first().is_some_and(|cmd| cmd == "connect") {
        let Ok(root) = offline::install_dir() else {
            eprintln!("Cannot locate the protected SDK directory");
            return ExitCode::FAILURE;
        };
        let mut fixed = vec![
            "connect".into(),
            "--reviewed-dll".into(),
            root.join("sdk").join("WinUHidDevs.dll").into_os_string(),
        ];
        fixed.extend(args.into_iter().skip(1));
        fixed
    } else {
        args
    };
    match args.as_slice() {
        #[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
        [cmd, sid, lang, theme] if cmd == "driver-window" => {
            gui::files::maintenance::run(sid, lang, theme)
        }
        #[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
        [cmd, rest @ ..] if cmd == "driver" => offline::driver::run(rest),
        #[cfg(all(windows, target_arch = "x86_64", feature = "offline-bundle"))]
        [cmd, rest @ ..] if cmd == "offline" => offline::run(rest),
        [flag] if flag == "--version" => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        #[cfg(all(windows, target_arch = "x86_64", feature = "audio-probe"))]
        [cmd, flag, path, seconds, gain, options @ ..]
            if cmd == "coexist" && flag == "--reviewed-dll" =>
        {
            let config = match parse_options(options) {
                Ok((config, _))
                    if options.is_empty() || matches!(options, [key, _] if key == "--layout") =>
                {
                    config
                }
                _ => {
                    eprintln!("Expected optional --layout position|name");
                    return ExitCode::FAILURE;
                }
            };
            match app::coexist(path.as_ref(), seconds, gain, config) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("Coexistence trial: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        [cmd, flag, path, options @ ..] if cmd == "connect" && flag == "--reviewed-dll" => {
            let (config, rumble) = match parse_options(options) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("{error}\n{USAGE}");
                    return ExitCode::FAILURE;
                }
            };
            #[cfg(all(windows, target_arch = "x86_64"))]
            match tokio::runtime::Runtime::new()
                .map_err(Box::<dyn std::error::Error>::from)
                .and_then(|rt| rt.block_on(app::run(path.as_ref(), config, rumble)))
            {
                Ok(()) => return ExitCode::SUCCESS,
                Err(error) => eprintln!("{error}"),
            }
            #[cfg(not(all(windows, target_arch = "x86_64")))]
            {
                let _ = (path, config, rumble);
                eprintln!("Requires Windows x64");
            }
            ExitCode::FAILURE
        }
        #[cfg(all(windows, target_arch = "x86_64"))]
        [] => match gui::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Unable to open NSPro2 Connect: {error}");
                ExitCode::FAILURE
            }
        },
        #[cfg(not(all(windows, target_arch = "x86_64")))]
        [] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[test]
fn layouts_are_explicit_and_position_is_default() {
    assert_eq!(parse_options(&[]).unwrap().0.layout, Layout::Position);
    let parse = |args: &str| {
        parse_options(
            &args
                .split_whitespace()
                .map(OsString::from)
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        parse("--layout position").unwrap().0.layout,
        Layout::Position
    );
    assert_eq!(parse("").unwrap().1, Rumble::Game);
    assert_eq!(parse("--rumble off").unwrap().1, Rumble::Off);
    assert_eq!(parse("--rumble probe").unwrap().1, Rumble::Probe);
    assert_eq!(parse("--rumble game").unwrap().1, Rumble::Game);
    assert_eq!(
        parse(
            "--map GL=xbox:A --layout name --map GR=xbox:B --map C=key:Space --map Capture=key:F12"
        )
        .unwrap()
        .0
        .layout,
        Layout::Name
    );
    assert!(parse("--capture-key f10 --map C=key:Space").is_ok());
    for bad in [
        "--capture-key",
        "--capture-key F13",
        "--capture-key Shift+F10",
        "--capture-key F10 --capture-key F11",
        "--capture-key F10 --map capture=off",
        "--map Capture=key:F10 --capture-key F10",
        "--rumble",
        "--rumble unknown",
        "--rumble game --rumble off",
        "--layout unknown",
        "--layout",
        "--layout name --layout name",
        "--map",
        "--map A",
        "--map X=off --map x=key:F1",
        "--map +=off --map Plus=off",
        "--map Unknown=off",
        "--map A=xbox:Q",
        "--map A=key:F13",
        "--map A=key:Shift+F12",
        "--map A=",
        "--other x",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}
