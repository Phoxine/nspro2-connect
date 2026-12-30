#[cfg(all(windows, target_arch = "x86_64"))]
use nspro2_windows::virtual_gamepad::vigem_probe as probe;

#[cfg(all(windows, target_arch = "x86_64"))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let exercise = match args.as_slice() {
        [] => false,
        [flag] if flag == "--exercise-reviewed-bus" => true,
        _ => return Err("Usage: vigem_probe [--exercise-reviewed-bus]".into()),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let mut task = tokio::task::spawn_blocking(move || probe::run(exercise, &flag));
    tokio::select! {
        result = &mut task => result??,
        signal = tokio::signal::ctrl_c() => {
            stop.store(true, Ordering::Relaxed);
            task.await??;
            signal?;
        }
    }
    Ok(())
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() -> Result<(), &'static str> {
    Err("Requires Windows x64")
}
