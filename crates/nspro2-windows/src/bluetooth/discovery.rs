use btleplug::{
    api::{Central, Manager as _, Peripheral as _},
    platform::{Manager, Peripheral},
};
use nspro2_core::protocol::{self, COMPANY};
use tokio::time::{Duration, sleep, timeout};

type Result<T> = std::result::Result<T, &'static str>;

pub async fn scan(
    cancel: impl std::future::Future<Output = ()>,
) -> Result<(btleplug::platform::Adapter, Peripheral)> {
    tokio::pin!(cancel);
    let select_adapter = async {
        let manager = Manager::new().await.map_err(|_| "Bluetooth unavailable")?;
        manager
            .adapters()
            .await
            .map_err(|_| "Cannot enumerate adapters")?
            .into_iter()
            .next()
            .ok_or("No adapter")
    };
    let adapter = tokio::select! {
        _ = &mut cancel => return Err("Scan cancelled"),
        result = timeout(Duration::from_secs(10), select_adapter) =>
            result.map_err(|_| "Adapter lookup timed out")??,
    };
    println!("Scanning for one Switch 2 Pro Controller for up to 60 seconds");
    let search = async {
        adapter
            .start_scan(Default::default())
            .await
            .map_err(|_| "Scan failed")?;
        find_controller(&adapter).await
    };
    let result = tokio::select! {
        _ = cancel => Ok(Err("Scan cancelled")),
        found = timeout(Duration::from_secs(60), search) => found,
    };
    timeout(Duration::from_secs(5), adapter.stop_scan())
        .await
        .map_err(|_| "Stop scan timed out")?
        .map_err(|_| "Cannot stop scan")?;
    let device = result.map_err(|_| "No matching Pro controller advertised")??;
    Ok((adapter, device))
}

async fn find_controller(adapter: &btleplug::platform::Adapter) -> Result<Peripheral> {
    let mut seen = false;
    let mut nintendo = false;
    loop {
        sleep(Duration::from_millis(250)).await;
        let mut found = None;
        for device in adapter
            .peripherals()
            .await
            .map_err(|_| "Cannot enumerate devices")?
        {
            if !seen {
                println!("BLE advertisements detected");
                seen = true;
            }
            if let Ok(Some(props)) = device.properties().await
                && let Some(data) = props.manufacturer_data.get(&COMPANY)
            {
                if !nintendo {
                    println!(
                        "Nintendo advertisement, manufacturer payload length {}",
                        data.len()
                    );
                    nintendo = true;
                }
                if !protocol::is_pro(data) {
                    continue;
                }
                if found.is_some() {
                    return Err("Multiple Pro controllers, isolate one");
                }
                found = Some(device);
            }
        }
        if let Some(device) = found {
            println!("Pro 2 detected");
            return Ok(device);
        }
    }
}
