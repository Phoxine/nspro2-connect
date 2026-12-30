#[cfg(all(windows, target_arch = "x86_64"))]
use nspro2_windows::virtual_gamepad::probe;

#[cfg(all(windows, target_arch = "x86_64"))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [flag, path] = args.as_slice() else {
        return Err("Usage: xbox_probe --reviewed-dll <absolute path to WinUHidDevs.dll>".into());
    };
    let path = std::path::Path::new(path);
    if flag != "--reviewed-dll"
        || !path.is_absolute()
        || path.file_name() != Some("WinUHidDevs.dll".as_ref())
    {
        return Err("Provide --reviewed-dll and an absolute WinUHidDevs.dll path".into());
    }
    // SAFETY: operator must verify this SDK build and its native dependencies first.
    unsafe { probe::run(path).await }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() -> Result<(), &'static str> {
    Err("Requires Windows x64")
}
