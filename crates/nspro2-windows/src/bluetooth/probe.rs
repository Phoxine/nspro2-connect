use btleplug::{
    api::{CharPropFlags, Characteristic, Peripheral as _, WriteType},
    platform::Peripheral,
};
use futures_util::StreamExt;
use nspro2_core::protocol::{self, COMMAND, INPUT, SERVICE};
use tokio::time::{Duration, Instant, sleep, timeout};

type Result<T> = std::result::Result<T, &'static str>;

mod battery_probe;

pub enum Mode {
    Baseline,
    Led,
    Throughput,
    AudioCheck,
    HeadsetCheck,
    BatteryCheck,
}

async fn print_interval(device: &Peripheral, phase: &str) {
    match device.connection_parameters().await {
        Ok(Some(params)) => println!(
            "{phase}: interval {} us, latency {} events",
            params.interval_us, params.latency
        ),
        _ => println!("{phase}: link parameters unavailable"),
    }
}

async fn read_status(device: &Peripheral, c: &Characteristic) {
    let id = c.uuid.as_u128();
    match timeout(Duration::from_secs(2), device.read(c)).await {
        Ok(Ok(bytes)) => {
            let len = bytes.len();
            if id == protocol::AUDIO_INPUT {
                println!(
                    "Extended read: {len} bytes, A/jack {:?}",
                    protocol::headset_status(&bytes)
                );
            } else if id == INPUT {
                println!(
                    "0x09 read: {len} bytes, A {:?}",
                    protocol::controls(&bytes).map(|v| v[0] & 2 != 0)
                );
            } else {
                println!(
                    "0x05 read: {len} bytes, jack {:?}",
                    protocol::jack_flag(id, &bytes)
                );
            }
        }
        Ok(Err(_)) => println!("Read failed on {}", c.uuid),
        Err(_) => println!("Read timeout on {}", c.uuid),
    }
}

async fn observe(device: &Peripheral, mode: Mode) -> Result<()> {
    device
        .discover_services()
        .await
        .map_err(|_| "Service discovery failed")?;
    if matches!(mode, Mode::BatteryCheck) {
        return battery_probe::observe(device).await;
    }
    let chars = device.characteristics();
    let headset = matches!(mode, Mode::HeadsetCheck);
    if !headset {
        for c in &chars {
            println!("GATT {} {} {:?}", c.service_uuid, c.uuid, c.properties);
        }
    }
    let find = |id, flags| {
        chars.iter().find(|c| {
            c.service_uuid.as_u128() == SERVICE
                && c.uuid.as_u128() == id
                && c.properties.contains(flags)
        })
    };
    let led = matches!(mode, Mode::Led);
    let audio_check = matches!(mode, Mode::AudioCheck);
    let input = if headset {
        for id in [INPUT, protocol::INPUT_05, protocol::AUDIO_INPUT] {
            if let Some(c) = find(id, CharPropFlags::READ) {
                read_status(device, c).await;
            }
        }
        find(protocol::AUDIO_INPUT, CharPropFlags::NOTIFY).ok_or("Missing headset report")?
    } else if audio_check {
        let write = CharPropFlags::WRITE_WITHOUT_RESPONSE;
        println!("MTU after discovery: {}", device.mtu());
        println!(
            "Audio setup writable: {}, output writable: {}, extended notify: {}",
            find(protocol::AUDIO_SETUP, write).is_some(),
            find(protocol::AUDIO_OUTPUT, write).is_some(),
            find(protocol::AUDIO_INPUT, CharPropFlags::NOTIFY).is_some()
        );
        find(protocol::INPUT_05, CharPropFlags::NOTIFY).ok_or("Missing report 0x05 notification")?
    } else {
        find(INPUT, CharPropFlags::NOTIFY).ok_or("Missing Pro input notification")?
    };
    let command = find(COMMAND, CharPropFlags::WRITE_WITHOUT_RESPONSE);
    let mut stream = device
        .notifications()
        .await
        .map_err(|_| "No notification stream")?;
    device
        .subscribe(input)
        .await
        .map_err(|_| "Subscribe failed")?;
    if headset {
        println!("Headset input subscribed. Press A and insert/remove headphones.");
    } else if audio_check {
        println!("Start unplugged. Finish three cycles within 30 seconds of first insertion.");
    } else {
        println!("Subscribed. Press and release A, then move each stick.");
    }
    let mut reply = None;
    let mut submitted = false;
    let mut ack = None;
    if led {
        if let Some(c) = find(protocol::RESPONSE, CharPropFlags::NOTIFY)
            && device.subscribe(c).await.is_ok()
        {
            reply = Some(c);
        } else {
            eprintln!("LED response subscription unavailable");
        }
        match command {
            Some(c) => submitted = write_led(device, c).await,
            None => eprintln!("LED write unavailable"),
        }
    }
    let end = sleep(Duration::from_secs(30));
    tokio::pin!(end);
    let mut first = None;
    let mut last = Instant::now();
    let mut count = 0u64;
    let mut changes = 0u64;
    let mut previous = None;
    let mut jack = None;
    let mut status = None;
    let mut diagnostic = tokio::time::interval(Duration::from_secs(3));
    diagnostic.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let result = loop {
        tokio::select! {
            _ = &mut end => break Ok(()),
            _ = tokio::time::sleep_until(last + Duration::from_secs(5)), if count > 0 || !cfg!(target_os = "macos") => break Err("No input for five seconds"),
            _ = tokio::signal::ctrl_c() => break Err("Interrupted"),
            _ = diagnostic.tick(), if headset && count == 0 => {
                if !device.is_connected().await.unwrap_or(false) {
                    break Err("Disconnected before input");
                }
                if let Some(c) = find(INPUT, CharPropFlags::READ) {
                    read_status(device, c).await;
                }
            }
            event = stream.next() => {
                let Some(event) = event else { break Err("Input stream closed"); };
                if event.uuid.as_u128() == protocol::RESPONSE
                    && let Some(value) = protocol::led_response(&event.value) {
                    ack = Some(value);
                    println!("LED response ACK field: {value:#04x}");
                }
                if event.uuid != input.uuid {continue;}
                if headset {
                    let Some(current) = protocol::headset_status(&event.value) else {
                        println!("Unexpected headset report length {}, declared {:?}", event.value.len(), event.value.get(14));
                        break Err("Unsupported headset report");
                    };
                    last = Instant::now();
                    first.get_or_insert(last);
                    if status != Some(current) {
                        if status.is_some() { changes += 1; }
                        println!("Report {count}: A = {}, jack state = {:#04x}", current.0, current.1);
                        status = Some(current);
                    }
                    count += 1;
                    continue;
                }
                if audio_check {
                    let Some(flag) = protocol::jack_flag(event.uuid.as_u128(), &event.value) else {
                        break Err("Truncated report 0x05");
                    };
                    last = Instant::now();
                    first.get_or_insert(last);
                    if jack != Some(flag) {
                        if jack == Some(false) && changes == 0 {
                            end.as_mut().reset(last + Duration::from_secs(30));
                        }
                        if jack.is_some() { changes += 1; }
                        println!("Report {count}: candidate jack flag = {flag}");
                        jack = Some(flag);
                    }
                    count += 1;
                    continue;
                }
                let Some(&sample) = protocol::controls(&event.value) else {
                    break Err("Truncated Pro report");
                };
                last = Instant::now();
                first.get_or_insert(last);
                count += 1;
                if previous != Some(sample) {
                    if previous.is_some() { changes += 1; }
                    if changes < 5 || previous.is_some_and(|p: [u8;9]| p[..3] != sample[..3]) {
                        println!("Buttons and sticks: {sample:02x?}");
                    }
                    previous = Some(sample);
                }
            }
        }
    };
    let reply_cleanup = match reply {
        Some(c) => device
            .unsubscribe(c)
            .await
            .map_err(|_| "LED response unsubscribe failed"),
        None => Ok(()),
    };
    let cleanup = device
        .unsubscribe(input)
        .await
        .map_err(|_| "Unsubscribe failed");
    if audio_check {
        println!("MTU after observation: {}", device.mtu());
        println!("{count} reports, {changes} candidate jack transitions");
    } else {
        println!("{count} valid notifications, {changes} control changes");
    }
    if led {
        println!("LED submitted: {submitted}, response byte: {ack:02x?}");
    }
    if let Some(start) = first {
        let seconds = last.duration_since(start).as_secs_f64();
        if seconds >= 1.0 {
            let rate = (count - 1) as f64 / seconds;
            println!("{rate:.1} Hz, mean interval {:.2} ms", 1000.0 / rate);
        }
    }
    result?;
    cleanup?;
    reply_cleanup?;
    if led && !submitted {
        return Err("LED write not submitted");
    }
    if count < 2 {
        return Err("Insufficient input reports");
    }
    if !device.is_connected().await.unwrap_or(false) {
        return Err("Disconnected");
    }
    Ok(())
}

async fn write_led(device: &Peripheral, command: &Characteristic) -> bool {
    match device
        .write(command, &protocol::PLAYER_ONE, WriteType::WithoutResponse)
        .await
    {
        Ok(()) => {
            println!("LED write submitted. Verify player one LED visually.");
            true
        }
        Err(_) => {
            eprintln!("LED write failed");
            false
        }
    }
}

pub async fn run(mode: Mode) -> Result<()> {
    let (_adapter, device) = super::discovery::scan(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await?;
    let limit = if matches!(mode, Mode::BatteryCheck) {
        180
    } else if matches!(mode, Mode::AudioCheck) {
        90
    } else {
        60
    };
    let result = timeout(Duration::from_secs(limit), async {
        device.connect().await.map_err(|_| "Connection failed")?;
        print_interval(&device, "Connected").await;
        if matches!(mode, Mode::Throughput) {
            device
                .request_connection_parameters(
                    btleplug::api::ConnectionParameterPreset::ThroughputOptimized,
                )
                .await
                .map_err(|_| "Throughput request failed")?;
            println!("Throughput preference accepted");
        }
        let result = observe(&device, mode).await;
        print_interval(&device, "Before disconnect").await;
        result
    })
    .await
    .unwrap_or(Err("Connection or observation timed out"));
    let cleanup = timeout(Duration::from_secs(5), device.disconnect()).await;
    if !matches!(cleanup, Ok(Ok(()))) {
        eprintln!("Disconnect unconfirmed");
        result?;
        return Err("Disconnect failed");
    }
    result
}
