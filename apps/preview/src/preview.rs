use preview::{PreviewApp, PreviewEnvelope, MAX_EXPLORER_MESSAGE_BYTES};
use std::error::Error;
use std::io::{self, BufRead, Read, Write};
use std::sync::mpsc::channel;

fn main() -> Result<(), Box<dyn Error>> {
    let (incoming_sender, incoming) = channel();
    std::thread::spawn(move || read_explorer_messages(incoming_sender));
    let (outgoing, outgoing_receiver) = channel::<PreviewEnvelope>();
    std::thread::spawn(move || write_preview_events(outgoing_receiver));

    let executable = std::env::current_exe()?;
    let worker_name = if cfg!(target_os = "windows") {
        "preview-worker.exe"
    } else {
        "preview-worker"
    };
    let worker_path = executable.with_file_name(worker_name);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(eframe::egui::IconData {
                rgba: design_tokens::ui::IconKind::Preview.rgba(64),
                width: 64,
                height: 64,
            })
            .with_inner_size([960.0, 720.0])
            .with_min_inner_size([420.0, 320.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Preview",
        options,
        Box::new(move |context| {
            let mut app =
                PreviewApp::new(worker_path, incoming, outgoing).map_err(io::Error::other)?;
            if let Some(file) = std::env::args_os().nth(1) {
                app.open_path(&context.egui_ctx, file.as_ref());
            }
            Ok(Box::new(app))
        }),
    )
    .inspect_err(|_error| {
        #[cfg(windows)]
        design_tokens::ui::win32::show_no_window("Preview", &_error.to_string());
    })?;
    Ok(())
}

fn read_explorer_messages(sender: std::sync::mpsc::Sender<String>) {
    let stdin = io::stdin();
    loop {
        let mut message = String::new();
        let read = stdin
            .lock()
            .take((MAX_EXPLORER_MESSAGE_BYTES + 3) as u64)
            .read_line(&mut message);
        match read {
            Ok(0) => break,
            Ok(_) => {
                let oversized = message.len() > MAX_EXPLORER_MESSAGE_BYTES + 2
                    || (message.len() > MAX_EXPLORER_MESSAGE_BYTES && !message.ends_with('\n'));
                if sender.send(message).is_err() || oversized {
                    break;
                }
            }
            Err(error) => {
                eprintln!("Preview Explorer input failed: {error}");
                break;
            }
        }
    }
}

fn write_preview_events(receiver: std::sync::mpsc::Receiver<PreviewEnvelope>) {
    let stdout = io::stdout();
    for envelope in receiver {
        match envelope.to_json() {
            Ok(message) => {
                if writeln!(stdout.lock(), "{message}")
                    .and_then(|_| stdout.lock().flush())
                    .is_err()
                {
                    break;
                }
            }
            Err(error) => {
                eprintln!("Preview Explorer output failed: {error}");
                break;
            }
        }
    }
}
