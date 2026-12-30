use super::winuhid;
use nspro2_core::controller::Xbox;
use std::{io, path::Path, time::Duration};

/// # Safety
/// Requires the reviewed x64 WinUHidXOne ABI and a trusted DLL directory.
pub async unsafe fn run(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: caller guarantees SDK compatibility.
    let pad = unsafe { winuhid::open(path, Default::default())? };
    println!("Open joy.cpl or Steam input test. Ctrl+C stops.");
    let sequence = async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        for _ in 0..3 {
            println!("A, left X+, right Y raw 0x4000 (XInput Y+), LT full, RT half");
            pad.send_state(Xbox {
                buttons: 0x1000,
                lx: 0x4000,
                ry: 0x3fff,
                lt: 255,
                rt: 128,
                ..Xbox::default()
            })?;
            tokio::time::sleep(Duration::from_secs(2)).await;
            pad.send_state(Xbox::default())?;
            println!("Neutral");
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        println!("Trigger game rumble within 60 seconds");
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok::<_, io::Error>(())
    };
    tokio::select! {
        result = sequence => result?,
        stopped = tokio::signal::ctrl_c() => stopped?,
    }
    Ok(())
}
