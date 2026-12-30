#[cfg(any(target_os = "macos", all(windows, target_arch = "x86_64")))]
use nspro2_windows::bluetooth::probe;

#[cfg(any(target_os = "macos", all(windows, target_arch = "x86_64")))]
#[tokio::main]
async fn main() -> Result<(), &'static str> {
    let mode = parse_mode(&std::env::args_os().skip(1).collect::<Vec<_>>())?;
    probe::run(mode).await
}

#[cfg(any(target_os = "macos", all(windows, target_arch = "x86_64")))]
fn parse_mode(args: &[std::ffi::OsString]) -> Result<probe::Mode, &'static str> {
    Ok(match args {
        [] => probe::Mode::Baseline,
        [flag] if flag == "--led" => probe::Mode::Led,
        [flag] if flag == "--throughput" => probe::Mode::Throughput,
        [flag] if flag == "--audio-check" => probe::Mode::AudioCheck,
        [flag] if flag == "--battery-check" => probe::Mode::BatteryCheck,
        [flag] if flag == "--headset-check" => probe::Mode::HeadsetCheck,
        _ => {
            return Err(
                "Usage: ble_probe [--led | --throughput | --audio-check | --headset-check | --battery-check]",
            );
        }
    })
}

#[cfg(all(test, any(target_os = "macos", all(windows, target_arch = "x86_64"))))]
#[test]
fn baseline_and_throughput_are_separate_from_writes() {
    assert!(matches!(parse_mode(&[]), Ok(probe::Mode::Baseline)));
    assert!(matches!(
        parse_mode(&["--throughput".into()]),
        Ok(probe::Mode::Throughput)
    ));
    assert!(matches!(
        parse_mode(&["--led".into()]),
        Ok(probe::Mode::Led)
    ));
    assert!(parse_mode(&["--throughput".into(), "--led".into()]).is_err());
    assert!(matches!(
        parse_mode(&["--audio-check".into()]),
        Ok(probe::Mode::AudioCheck)
    ));
    assert!(parse_mode(&["--audio-check".into(), "--led".into()]).is_err());
}

#[cfg(all(test, any(target_os = "macos", all(windows, target_arch = "x86_64"))))]
#[test]
fn battery_check_runs_alone() {
    assert!(matches!(
        parse_mode(&["--battery-check".into()]),
        Ok(probe::Mode::BatteryCheck)
    ));
    for other in ["--led", "--throughput", "--audio-check", "--headset-check"] {
        assert!(parse_mode(&["--battery-check".into(), other.into()]).is_err());
    }
}

#[cfg(not(any(target_os = "macos", all(windows, target_arch = "x86_64"))))]
fn main() -> Result<(), &'static str> {
    Err("Requires macOS or Windows x64")
}
