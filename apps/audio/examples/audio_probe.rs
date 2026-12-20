#[cfg(windows)]
use audio_core::{
    ApplicationId, ApplicationPreset, ApplicationVolume, AudioBackend, DeviceId, DeviceSnapshot,
    OutputFavorites, SoundSettingsPage, SwitchDirection, Volume, WindowsAudioBackend,
};
#[cfg(windows)]
use std::sync::{Arc, mpsc};
#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("audio-probe requires Windows");
    std::process::exit(2);
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        return Err(usage());
    };
    if command == "help" && args.len() == 1 {
        println!("{}", usage());
        return Ok(());
    }
    let valid = match command {
        "devices"
        | "capabilities"
        | "capabilities-undocumented"
        | "open-settings"
        | "open-volume-mixer" => args.len() == 1,
        "apps" | "preset-apply" | "set-default" | "set-default-undocumented" => args.len() == 2,
        "cycle" | "cycle-undocumented" => {
            args.len() >= 3 && matches!(args[1].as_str(), "next" | "previous")
        }
        "set-volume" | "set-mute" => args.len() == 5,
        "watch" => args.len() == 2,
        _ => false,
    };
    if !valid {
        return Err(usage());
    }

    let backend = if matches!(
        command,
        "capabilities-undocumented" | "set-default-undocumented" | "cycle-undocumented"
    ) {
        WindowsAudioBackend::new_with_undocumented_default_control()
    } else {
        WindowsAudioBackend::new()
    };
    let backend = backend.map_err(|error| error.to_string())?;
    match command {
        "devices" => print_devices(&backend),
        "capabilities" | "capabilities-undocumented" => {
            let capabilities = backend.capabilities();
            println!(
                "can_set_default_output\t{}",
                capabilities.can_set_default_output
            );
            println!(
                "can_open_sound_settings\t{}",
                capabilities.can_open_sound_settings
            );
            Ok(())
        }
        "open-settings" => backend
            .open_sound_settings(SoundSettingsPage::Sound)
            .map_err(|error| error.to_string()),
        "open-volume-mixer" => backend
            .open_sound_settings(SoundSettingsPage::VolumeMixer)
            .map_err(|error| error.to_string()),
        "cycle" | "cycle-undocumented" => cycle(&backend, &args),
        "apps" => {
            let device_id = parse_device_id(&args[1])?;
            print_applications(&backend, &device_id)
        }
        "preset-apply" => {
            let device_id = parse_device_id(&args[1])?;
            preset_apply(&backend, &device_id)
        }
        "set-volume" => {
            let id = parse_application_id(&args[1], &args[2], &args[3])?;
            let requested = parse_volume(&args[4])?;
            backend
                .set_application_volume(&id, requested)
                .map_err(|error| error.to_string())?;
            let actual = read_application(&backend, &id)?;
            print_application(&actual);
            if (actual.volume.get() - requested.get()).abs() > 0.01 {
                Err(format!(
                    "volume readback {} did not match requested {}",
                    actual.volume.get(),
                    requested.get()
                ))
            } else {
                Ok(())
            }
        }
        "set-mute" => {
            let id = parse_application_id(&args[1], &args[2], &args[3])?;
            let requested = match args[4].as_str() {
                "on" => true,
                "off" => false,
                _ => return Err("mute value must be 'on' or 'off'".to_owned()),
            };
            backend
                .set_application_mute(&id, requested)
                .map_err(|error| error.to_string())?;
            let actual = read_application(&backend, &id)?;
            print_application(&actual);
            if actual.muted != requested {
                Err(format!(
                    "mute readback {} did not match requested {requested}",
                    actual.muted
                ))
            } else {
                Ok(())
            }
        }
        "set-default" | "set-default-undocumented" => {
            let requested = parse_device_id(&args[1])?;
            backend
                .set_default_output(&requested)
                .map_err(|error| error.to_string())?;
            let snapshot = read_devices(&backend)?;
            print_default(&snapshot);
            if snapshot.default_output_id.as_ref() != Some(&requested) {
                Err("default output readback did not match the requested device".to_owned())
            } else {
                Ok(())
            }
        }
        "watch" => watch(&backend, &args[1]),
        _ => Err(usage()),
    }
}

#[cfg(windows)]
fn usage() -> String {
    concat!(
        "usage:\n",
        "  audio-probe devices\n",
        "  audio-probe capabilities\n",
        "  audio-probe capabilities-undocumented\n",
        "  audio-probe apps <device-id>\n",
        "  audio-probe preset-apply <device-id>\n",
        "  audio-probe set-volume <device-id> <session-instance-id> <process-id> <0.0-1.0>\n",
        "  audio-probe set-mute <device-id> <session-instance-id> <process-id> <on|off>\n",
        "  audio-probe set-default <device-id>\n",
        "  audio-probe set-default-undocumented <device-id>\n",
        "  audio-probe cycle <next|previous> <device-id>...\n",
        "  audio-probe cycle-undocumented <next|previous> <device-id>...\n",
        "  audio-probe open-settings\n",
        "  audio-probe open-volume-mixer\n",
        "  audio-probe watch <1-3600-seconds>"
    )
    .to_owned()
}

#[cfg(windows)]
fn parse_device_id(value: &str) -> Result<DeviceId, String> {
    DeviceId::new(value).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn parse_application_id(
    device_id: &str,
    session_instance_id: &str,
    process_id: &str,
) -> Result<ApplicationId, String> {
    let process_id = process_id
        .parse::<u32>()
        .map_err(|error| format!("invalid process ID: {error}"))?;
    ApplicationId::new(parse_device_id(device_id)?, session_instance_id, process_id)
        .map_err(|error| error.to_string())
}

#[cfg(windows)]
fn parse_volume(value: &str) -> Result<Volume, String> {
    let value = value
        .parse::<f32>()
        .map_err(|error| format!("invalid volume: {error}"))?;
    Volume::new(value).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn read_devices(backend: &WindowsAudioBackend) -> Result<DeviceSnapshot, String> {
    backend.output_devices().map_err(|error| error.to_string())
}

#[cfg(windows)]
fn print_default(snapshot: &DeviceSnapshot) {
    match snapshot.default_output_id.as_ref() {
        Some(id) => println!("default\t{id}"),
        None => println!("default\t<none>"),
    }
}

#[cfg(windows)]
fn print_devices(backend: &WindowsAudioBackend) -> Result<(), String> {
    let snapshot = read_devices(backend)?;
    print_default(&snapshot);
    for device in &snapshot.devices {
        println!(
            "device\t{}\t{:?}\t{:?}",
            device.id, device.state, device.name
        );
    }
    Ok(())
}

#[cfg(windows)]
fn print_application(application: &ApplicationVolume) {
    println!(
        "app\t{}\t{}\t{}\t{:.6}\t{}\t{:?}",
        application.id.device_id().as_str(),
        application.id.session_instance_id(),
        application.id.process_id(),
        application.volume.get(),
        application.muted,
        application.display_name
    );
}

#[cfg(windows)]
fn print_applications(backend: &WindowsAudioBackend, device_id: &DeviceId) -> Result<(), String> {
    let applications = backend
        .applications(device_id)
        .map_err(|error| error.to_string())?;
    for application in &applications {
        print_application(application);
    }
    Ok(())
}

#[cfg(windows)]
fn read_application(
    backend: &WindowsAudioBackend,
    id: &ApplicationId,
) -> Result<ApplicationVolume, String> {
    backend
        .applications(id.device_id())
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|application| application.id == *id)
        .ok_or_else(|| "audio session disappeared during readback".to_owned())
}

#[cfg(windows)]
fn preset_apply(backend: &WindowsAudioBackend, device_id: &DeviceId) -> Result<(), String> {
    let preset = ApplicationPreset::capture_for_device(backend, device_id)
        .map_err(|error| error.to_string())?;
    let report = preset.apply(backend);
    for entry in report.entries() {
        println!(
            "preset\t{}\t{:?}\t{:?}",
            entry.application_id.session_instance_id(),
            entry.volume_set,
            entry.mute_set
        );
    }
    if !report.is_success() {
        return Err("preset apply reported one or more failures".to_owned());
    }
    let actual = ApplicationPreset::capture_for_device(backend, device_id)
        .map_err(|error| error.to_string())?;
    if actual.applications().len() != preset.applications().len() {
        return Err("preset readback changed the session count".to_owned());
    }
    for expected in preset.applications() {
        let actual = actual
            .applications()
            .iter()
            .find(|candidate| candidate.id == expected.id)
            .ok_or_else(|| "preset readback lost a session".to_owned())?;
        if (actual.volume.get() - expected.volume.get()).abs() > 0.01
            || actual.muted != expected.muted
        {
            return Err(format!(
                "preset readback differed for {}",
                expected.id.session_instance_id()
            ));
        }
    }
    println!("preset\tverified\t{}", report.len());
    Ok(())
}

#[cfg(windows)]
fn cycle(backend: &WindowsAudioBackend, args: &[String]) -> Result<(), String> {
    let direction = match args[1].as_str() {
        "next" => SwitchDirection::Next,
        "previous" => SwitchDirection::Previous,
        _ => return Err("cycle direction must be 'next' or 'previous'".to_owned()),
    };
    let ids = args[2..]
        .iter()
        .map(|value| parse_device_id(value))
        .collect::<Result<Vec<_>, _>>()?;
    let favorites = OutputFavorites::new(ids);
    let target = backend
        .cycle_default_output(&favorites, direction)
        .map_err(|error| error.to_string())?;
    println!("default\t{target}");
    Ok(())
}

#[cfg(windows)]
fn watch(backend: &WindowsAudioBackend, value: &str) -> Result<(), String> {
    let seconds = value
        .parse::<u64>()
        .map_err(|error| format!("invalid watch duration: {error}"))?;
    if !(1..=3600).contains(&seconds) {
        return Err("watch duration must be between 1 and 3600 seconds".to_owned());
    }
    let (sender, receiver) = mpsc::channel();
    let subscription = backend
        .subscribe(Arc::new(move |event| {
            let _ = sender.send(event);
        }))
        .map_err(|error| error.to_string())?;
    println!("watching\t{seconds}");
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let timeout = deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(250));
        match receiver.recv_timeout(timeout) {
            Ok(event) => println!("event\t{event:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("event channel disconnected".to_owned());
            }
        }
    }
    drop(subscription);
    println!("subscription-dropped");
    Ok(())
}
