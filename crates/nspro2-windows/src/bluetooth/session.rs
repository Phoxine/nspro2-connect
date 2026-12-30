//! Session I/O. The application owns cancellation, deadlines and teardown order.
use btleplug::api::{
    Central, CentralEvent, CharPropFlags, ConnectionParameterPreset, Peripheral as _, WriteType,
};
pub use btleplug::{
    Error, Result as BleResult,
    api::{Characteristic, ValueNotification},
    platform::{Adapter, Peripheral},
};
use futures_util::{StreamExt, stream::BoxStream};
use nspro2_core::protocol;
use tokio::time::{Duration, timeout};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub async fn disconnect_events(
    adapter: &Adapter,
    device: &Peripheral,
) -> Result<BoxStream<'static, bool>> {
    let stream = timeout(Duration::from_secs(10), adapter.events())
        .await
        .map_err(|_| "BLE adapter events timed out")?
        .map_err(|_| "BLE adapter events unavailable")?;
    let id = device.id();
    Ok(stream
        .fuse()
        .map(move |event| matches!(event, CentralEvent::DeviceDisconnected(i) if i == id))
        .boxed())
}

pub async fn initialize(device: &Peripheral) -> Result<Characteristic> {
    device.connect().await.map_err(|_| "BLE connect failed")?;
    if device
        .request_connection_parameters(ConnectionParameterPreset::ThroughputOptimized)
        .await
        .is_err()
    {
        eprintln!("Throughput preference unavailable. Continuing with default parameters.");
    }
    device
        .discover_services()
        .await
        .map_err(|_| "Service discovery failed")?;
    device
        .characteristics()
        .into_iter()
        .find(|c| {
            c.service_uuid.as_u128() == protocol::SERVICE
                && c.uuid.as_u128() == protocol::INPUT
                && c.properties.contains(CharPropFlags::NOTIFY)
        })
        .ok_or_else(|| "Missing input characteristic".into())
}

pub async fn player_one(device: &Peripheral) -> Result<()> {
    let command = device
        .characteristics()
        .into_iter()
        .find(|c| {
            c.service_uuid.as_u128() == protocol::SERVICE
                && c.uuid.as_u128() == protocol::COMMAND
                && c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
        })
        .ok_or("Player light command unavailable")?;
    device
        .write(&command, &protocol::PLAYER_ONE, WriteType::WithoutResponse)
        .await
        .map_err(|_| "Player light write failed".into())
}

pub async fn notifications(
    device: &Peripheral,
) -> BleResult<BoxStream<'static, ValueNotification>> {
    device.notifications().await
}
pub async fn subscribe(device: &Peripheral, c: &Characteristic) -> BleResult<()> {
    device.subscribe(c).await
}
pub async fn unsubscribe(device: &Peripheral, c: &Characteristic) -> BleResult<()> {
    device.unsubscribe(c).await
}
pub async fn is_connected(device: &Peripheral) -> BleResult<bool> {
    device.is_connected().await
}
pub async fn disconnect(device: &Peripheral) -> BleResult<()> {
    device.disconnect().await
}

pub fn rumble_channel(device: &Peripheral) -> Option<Characteristic> {
    device.characteristics().into_iter().find(|c| {
        c.service_uuid.as_u128() == protocol::SERVICE
            && c.uuid.as_u128() == protocol::rumble::OUTPUT
            && c.properties.contains(CharPropFlags::WRITE_WITHOUT_RESPONSE)
    })
}
pub fn mtu(device: &Peripheral) -> u16 {
    device.mtu()
}
pub async fn write_rumble(
    device: &Peripheral,
    channel: &Characteristic,
    report: &[u8; 33],
) -> bool {
    device
        .write(channel, report, WriteType::WithoutResponse)
        .await
        .is_ok()
}

#[cfg(feature = "playback")]
pub async fn subscribe_playback(
    device: &Peripheral,
    attempted: &mut Vec<Characteristic>,
    live: bool,
) -> Result<()> {
    let chars = device.characteristics();
    let channels: &[u128] = if live {
        &[protocol::RESPONSE]
    } else {
        &[protocol::RESPONSE, protocol::INPUT_05]
    };
    for &id in channels {
        let channel = chars
            .iter()
            .find(|c| {
                c.service_uuid.as_u128() == protocol::SERVICE
                    && c.uuid.as_u128() == id
                    && c.properties.contains(CharPropFlags::NOTIFY)
            })
            .ok_or("Missing playback notification")?;
        attempted.push(channel.clone());
        device.subscribe(channel).await?;
    }
    Ok(())
}
