use super::{
    CharPropFlags, Characteristic, Duration, Instant, Peripheral, Result, StreamExt, timeout,
};
use btleplug::api::Peripheral as _;
use nspro2_core::protocol::{INPUT, INPUT_05, SERVICE, battery};

const BAS: u128 = 0x0000180f_0000_1000_8000_00805f9b34fb;
const LEVEL: u128 = 0x00002a19_0000_1000_8000_00805f9b34fb;
const LIMIT: Duration = Duration::from_secs(4);

async fn read_level(device: &Peripheral, c: &Characteristic) {
    if c.properties.contains(CharPropFlags::READ) {
        match timeout(LIMIT, device.read(c)).await {
            Ok(Ok(bytes)) => println!(
                "Battery Level read, percent {:?}",
                battery::percentage(&bytes)
            ),
            _ => println!("Battery Level read unavailable"),
        }
    }
}

#[derive(Default)]
struct Samples {
    last: Option<battery::Power>,
    changes: usize,
    count: usize,
}

impl Samples {
    fn record(&mut self, power: battery::Power) -> bool {
        self.count += 1;
        if self.last == Some(power) {
            return false;
        }
        self.changes += usize::from(self.last.replace(power).is_some());
        true
    }
}

async fn phase(
    device: &Peripheral,
    stream: &mut (impl futures_util::Stream<Item = btleplug::api::ValueNotification> + Unpin),
    c: &Characteristic,
    seconds: u64,
    native_notify: bool,
) -> Result<()> {
    timeout(LIMIT, device.subscribe(c))
        .await
        .map_err(|_| "Subscription timeout")?
        .map_err(|_| "Subscription failed")?;
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    let mut last = start;
    let mut samples = Samples::default();
    let mut range: Option<(u16, u16)> = None;
    let mut buttons = None;
    let mut button_changes = 0;
    let mut initial_axes = None;
    let mut max_travel = 0;
    let mut next = 10;
    let result = loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break Err("Interrupted"),
            _ = tokio::time::sleep_until(last + Duration::from_secs(5)) => break Err("Battery input stalled"),
            _ = tokio::time::sleep_until(end) => break Ok(()),
            event = stream.next() => {
                let Some(event) = event else { break Err("Stream closed") };
                let id = event.uuid.as_u128();
                let ms = start.elapsed().as_millis();
                if native_notify && id == LEVEL {
                    println!("{ms} ms Battery Level notification, percent {:?}", battery::percentage(&event.value));
                }
                if event.uuid != c.uuid { continue; }
                last = Instant::now();
                if id == INPUT_05 {
                    let Some(mv) = battery::voltage(id, &event.value) else {break Err("Truncated 05")};
                    if range.is_none() {
                        println!("{ms} ms 05 len={} raw={:02x?} candidate={mv} mV",event.value.len(),mv.to_le_bytes());
                    }
                    let (lo,hi) = range.get_or_insert((mv,mv));
                    *lo = (*lo).min(mv);
                    *hi = (*hi).max(mv);
                    samples.count += 1;
                } else {
                    let Some(power) = battery::power(id, &event.value) else {break Err("Truncated 09")};
                    let Some(input) = nspro2_core::protocol::decode(id, &event.value) else {
                        break Err("Invalid controls");
                    };
                    if buttons.replace(input.buttons).is_some_and(|old| old != input.buttons) {
                        button_changes += 1;
                    }
                    let baseline = initial_axes.get_or_insert(input.axes);
                    for (axis, &origin) in input.axes.iter().zip(baseline.iter()) {
                        max_travel = max_travel.max(axis.abs_diff(origin));
                    }
                    if samples.record(power) || start.elapsed().as_secs() >= next {
                        println!("{ms} ms 09 raw={:#04x} external={} charging={} level={:?} button_changes={button_changes} max_axis_delta={max_travel}",
                            power.raw, power.external, power.charging, power.level);
                        next = start.elapsed().as_secs() + 10;
                    }
                }
            }
        }
    };
    let cleanup = timeout(LIMIT, device.unsubscribe(c)).await;
    if c.uuid.as_u128() == INPUT {
        println!(
            "{} reports, {} raw power byte changes, {button_changes} button changes, max axis delta {max_travel}",
            samples.count, samples.changes
        );
    } else {
        println!("{} reports, voltage range (mV) {range:?}", samples.count);
    }
    if !matches!(cleanup, Ok(Ok(()))) {
        return Err("Battery unsubscribe failed");
    }
    result?;
    if samples.count < 2 {
        return Err("Insufficient battery samples");
    }
    Ok(())
}

pub(super) async fn observe(device: &Peripheral) -> Result<()> {
    let chars = device.characteristics();
    let level = chars
        .iter()
        .find(|c| c.service_uuid.as_u128() == BAS && c.uuid.as_u128() == LEVEL);
    println!(
        "180F present={}, 2A19 properties={:?}",
        device.services().iter().any(|s| s.uuid.as_u128() == BAS),
        level.map(|c| c.properties)
    );
    let find = |id| {
        chars.iter().find(|c| {
            c.service_uuid.as_u128() == SERVICE
                && c.uuid.as_u128() == id
                && c.properties.contains(CharPropFlags::NOTIFY)
        })
    };
    if let Some(c) = level {
        read_level(device, c).await;
    }
    let mut stream = device
        .notifications()
        .await
        .map_err(|_| "No notification stream")?;
    println!("Voltage phase (05), 8 seconds");
    let voltage = match find(INPUT_05) {
        Some(c) => phase(device, &mut stream, c, 8, false).await,
        None => Err("Missing 05"),
    };
    if let Err(reason) = voltage {
        eprintln!("Voltage unavailable: {reason}");
        if !matches!(
            reason,
            "Missing 05" | "Subscription failed" | "Battery input stalled"
        ) {
            return voltage;
        }
    }
    let input = find(INPUT).ok_or("Missing 09")?;
    let mut subscribed = None;
    if let Some(c) = level
        && c.properties.contains(CharPropFlags::NOTIFY)
    {
        if matches!(timeout(LIMIT, device.subscribe(c)).await, Ok(Ok(()))) {
            subscribed = Some(c);
        } else {
            println!("Battery Level subscription unavailable");
        }
    }
    println!("Power phase (09), 100 seconds");
    let power = phase(device, &mut stream, input, 100, subscribed.is_some()).await;
    if let Some(c) = subscribed
        && !matches!(timeout(LIMIT, device.unsubscribe(c)).await, Ok(Ok(())))
    {
        return Err("Battery Level unsubscribe failed");
    }
    power?;
    if let Some(c) = level {
        read_level(device, c).await;
    }
    voltage
}

#[test]
fn reconnect_reports_unchanged_initial_power_again() {
    let power = battery::power(INPUT, &[0; 15]).unwrap();
    for _ in 0..2 {
        let mut session = Samples::default();
        assert!(session.record(power));
        assert!(!session.record(power));
        assert_eq!((session.count, session.changes), (2, 0));
    }
}
