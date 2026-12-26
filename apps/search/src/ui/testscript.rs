//! Scripted GUI tests.
//!
//! The driver thread interacts with the real window through posted input
//! messages and synchronous requests, so the actual WndProc, edit control,
//! owner-drawn listbox, layout and painting all run. Assertions read a typed
//! snapshot from the UI thread; screenshots are rendered by the real paint
//! code into a BMP.
//!
//! Script syntax (one command per line, `#` comments):
//! `wait 100`, `type chrome`, `key down`, `filter apps`,
//! `assert count >= 1`, `waitfor file.status != scanning 3000`,
//! `screenshot D:\out\shot.bmp`, `latency`, `dump`, `quit`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use search_core::engine::FileSourceKind;
use search_core::model::{ProviderStatus, Source};

use super::log::Log;
use super::win32::*;

#[derive(Clone, Debug)]
pub struct StateDump {
    pub count: usize,
    pub selected: usize,
    pub query: String,
    pub first_title: String,
    pub first_source: Source,
    pub first_path: Option<PathBuf>,
    pub first_file_title: String,
    pub first_section: String,
    pub first_icon: String,
    pub first_icon_tone: String,
    pub selected_title: String,
    pub selected_icon: String,
    pub selected_icon_tone: String,
    pub sections: String,
    pub best: bool,
    pub duplicate_hits: usize,
    pub row_h: i32,
    pub dpi: i32,
    pub file_status: ProviderStatus,
    pub file_source: FileSourceKind,
    pub file_scanned: usize,
    pub actions: usize,
    pub visible: bool,
    pub focus: &'static str,
}

impl Default for StateDump {
    fn default() -> Self {
        Self {
            count: 0,
            selected: 0,
            query: String::new(),
            first_title: String::new(),
            first_source: Source::App,
            first_path: None,
            first_file_title: String::new(),
            first_section: String::new(),
            first_icon: String::new(),
            first_icon_tone: String::new(),
            selected_title: String::new(),
            selected_icon: String::new(),
            selected_icon_tone: String::new(),
            sections: String::new(),
            best: false,
            duplicate_hits: 0,
            row_h: 0,
            dpi: 96,
            file_status: ProviderStatus::Disabled,
            file_source: FileSourceKind::Disabled,
            file_scanned: 0,
            actions: 0,
            visible: false,
            focus: "edit",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ScriptTarget {
    pub main: HWND,
}

pub fn spawn(script: PathBuf, target: ScriptTarget, log: Log, failed: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("gui-test-script".into())
        .spawn(move || {
            run(&script, target, &log, &failed);
            let exit = if failed.load(Ordering::SeqCst) { 1 } else { 0 };
            log.write(format!("EXIT {exit}"));
            unsafe { PostMessageW(target.main, WM_APP_TEST_QUIT, 0, 0) };
        });
}

fn run(script: &std::path::Path, target: ScriptTarget, log: &Log, failed: &Arc<AtomicBool>) {
    log.write(format!("SCRIPT {}", script.display()));
    let text = match std::fs::read_to_string(script) {
        Ok(text) => text,
        Err(error) => {
            log.write(format!("FAIL could not read script: {error}"));
            failed.store(true, Ordering::SeqCst);
            return;
        }
    };
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (command, rest) = match line.split_once(char::is_whitespace) {
            Some((command, rest)) => (command, rest.trim()),
            None => (line, ""),
        };
        let outcome: Result<bool, String> = match command {
            "wait" => match rest.parse::<u64>() {
                Ok(ms) => {
                    std::thread::sleep(Duration::from_millis(ms));
                    Ok(true)
                }
                Err(_) => Err(format!("bad wait value {rest:?}")),
            },
            "type" => {
                let text = rest.trim_matches('"');
                type_text(target, text);
                Ok(true)
            }
            "key" => match parse_key(rest) {
                Some(vk) => {
                    let focus = unsafe { SendMessageW(target.main, WM_APP_SYNC, 0, 0) } as HWND;
                    unsafe { PostMessageW(focus, WM_KEYDOWN, vk, 1) };
                    flush(focus);
                    Ok(true)
                }
                None => Err(format!("unknown key {rest:?}")),
            },
            // `hover x y` / `click x y`, in main-window pixels; a point over
            // the result list goes to the list, as real pointer input would.
            "hover" | "click" => match point(rest) {
                Some((x, y)) => {
                    let message = if command == "hover" { WM_MOUSEMOVE } else { WM_LBUTTONDOWN };
                    let (to, x, y) = under(target.main, x, y);
                    let lparam = ((y << 16) | (x & 0xFFFF)) as isize;
                    unsafe { PostMessageW(to, message, 0, lparam) };
                    flush(to);
                    Ok(true)
                }
                None => Err(format!("bad point {rest:?}")),
            },
            "filter" => {
                let code = match rest.to_ascii_lowercase().as_str() {
                    "all" => 0,
                    "apps" | "app" => 1,
                    "settings" | "setting" => 2,
                    "files" | "file" => 3,
                    other => {
                        log.write(format!("FAIL line {}: unknown filter {other:?}", number + 1));
                        failed.store(true, Ordering::SeqCst);
                        continue;
                    }
                };
                unsafe { SendMessageW(target.main, WM_APP_FILTER, code as usize, 0) };
                Ok(true)
            }
            "toggle" => {
                unsafe { SendMessageW(target.main, WM_HOTKEY, 1, 0) };
                Ok(true)
            }
            "deactivate" => {
                unsafe { PostMessageW(target.main, WM_ACTIVATE, 0, 0) };
                flush(target.main);
                Ok(true)
            }
            "clearhistory" => {
                unsafe { SendMessageW(target.main, WM_APP_CLEAR_HISTORY, 0, 0) };
                Ok(true)
            }
            "assert" => {
                let dump = dump(target);
                match evaluate(rest, &dump) {
                    Ok((true, detail)) => {
                        log.write(format!("PASS {rest}  [{detail}]"));
                        Ok(true)
                    }
                    Ok((false, detail)) => {
                        log.write(format!("FAIL {rest}  [{detail}]"));
                        failed.store(true, Ordering::SeqCst);
                        Ok(false)
                    }
                    Err(error) => Err(error),
                }
            }
            "waitfor" => {
                let (expr, timeout) = match rest.rsplit_once(char::is_whitespace) {
                    Some((expr, timeout)) => (expr.trim(), timeout.trim().parse::<u64>().unwrap_or(2000)),
                    None => (rest, 2000),
                };
                let deadline = Instant::now() + Duration::from_millis(timeout);
                loop {
                    let dump = dump(target);
                    match evaluate(expr, &dump) {
                        Ok((true, detail)) => {
                            log.write(format!("PASS waitfor {expr}  [{detail}]"));
                            break Ok(true);
                        }
                        Ok((false, _)) if Instant::now() >= deadline => {
                            log.write(format!("FAIL waitfor {expr} timed out after {timeout} ms"));
                            failed.store(true, Ordering::SeqCst);
                            break Ok(false);
                        }
                        Ok((false, _)) => std::thread::sleep(Duration::from_millis(20)),
                        Err(error) => break Err(error),
                    }
                }
            }
            "screenshot" => {
                let path = rest.trim_matches('"');
                let wide = wide(path);
                unsafe {
                    SendMessageW(target.main, WM_APP_SCREENSHOT, 0, wide.as_ptr() as isize)
                };
                Ok(true)
            }
            "latency" => {
                unsafe { SendMessageW(target.main, WM_APP_LATENCY, 0, 0) };
                Ok(true)
            }
            "dump" => {
                let d = dump(target);
                log.write(format!(
                    "DUMP count={} selected={} query={:?} first={:?}/{:?} selected={:?}/{:?} file={:?}/{:?} actions={} visible={} focus={}",
                    d.count,
                    d.selected,
                    d.query,
                    d.first_title,
                    d.first_source,
                    d.selected_title,
                    d.selected_icon_tone,
                    d.file_status,
                    d.file_source,
                    d.actions,
                    d.visible,
                    d.focus
                ));
                Ok(true)
            }
            "quit" => break,
            other => Err(format!("unknown command {other:?}")),
        };
        if let Err(error) = outcome {
            log.write(format!("FAIL line {}: {error}", number + 1));
            failed.store(true, Ordering::SeqCst);
        }
    }
}

fn point(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(char::is_whitespace)?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// The window real pointer input at this main-window point would reach, and
/// the point in that window's coordinates.
fn under(main: HWND, x: i32, y: i32) -> (HWND, i32, i32) {
    unsafe {
        let child = ChildWindowFromPoint(main, POINT { x, y });
        if child == 0 || child == main {
            return (main, x, y);
        }
        let mut origin = POINT::default();
        ClientToScreen(child, &mut origin);
        ScreenToClient(main, &mut origin);
        (child, x - origin.x, y - origin.y)
    }
}

fn flush(target: HWND) {
    // A synchronous message to the *same* window the input was posted to
    // guarantees the posted messages were processed before we return.
    unsafe { SendMessageW(target, WM_APP_SYNC, 0, 0) };
}

fn type_text(target: ScriptTarget, text: &str) {
    let focus = unsafe { SendMessageW(target.main, WM_APP_SYNC, 0, 0) } as HWND;
    for unit in text.encode_utf16() {
        unsafe { PostMessageW(focus, WM_CHAR, unit as usize, 1) };
    }
    flush(focus);
}

fn dump(target: ScriptTarget) -> StateDump {
    let mut dump = StateDump::default();
    unsafe {
        SendMessageW(target.main, WM_APP_DUMP, 0, &mut dump as *mut StateDump as isize);
    }
    dump
}

fn parse_key(name: &str) -> Option<usize> {
    let vk = match name.trim().to_ascii_lowercase().as_str() {
        "down" => VK_DOWN,
        "up" => VK_UP,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "esc" | "escape" => VK_ESCAPE,
        "backspace" => VK_BACK,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "f5" => VK_F5,
        other => {
            let mut chars = other.chars();
            let ch = chars.next()?;
            if chars.next().is_some() || !ch.is_ascii_alphanumeric() {
                return None;
            }
            ch.to_ascii_uppercase() as usize
        }
    };
    Some(vk)
}

#[derive(Clone, Debug)]
enum Value {
    Num(i64),
    Text(String),
    Bool(bool),
}

fn field(dump: &StateDump, name: &str) -> Option<Value> {
    let value = match name {
        "count" => Value::Num(dump.count as i64),
        "selected" => Value::Num(dump.selected as i64),
        "query" => Value::Text(dump.query.clone()),
        "first.title" => Value::Text(dump.first_title.clone()),
        "first.source" => Value::Text(source_name(dump.first_source).to_string()),
        "first.path" => Value::Text(
            dump.first_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ),
        "file.first.title" => Value::Text(dump.first_file_title.clone()),
        "first.section" => Value::Text(dump.first_section.clone()),
        "first.icon" => Value::Text(dump.first_icon.clone()),
        "first.icon.tone" => Value::Text(dump.first_icon_tone.clone()),
        "selected.title" => Value::Text(dump.selected_title.clone()),
        "selected.icon" => Value::Text(dump.selected_icon.clone()),
        "selected.icon.tone" => Value::Text(dump.selected_icon_tone.clone()),
        "sections" => Value::Text(dump.sections.clone()),
        "best" => Value::Bool(dump.best),
        "duplicates" => Value::Num(dump.duplicate_hits as i64),
        "row.h" => Value::Num(dump.row_h as i64),
        "dpi" => Value::Num(dump.dpi as i64),
        "file.status" => Value::Text(status_name(dump.file_status).to_string()),
        "file.source" => Value::Text(file_source_name(dump.file_source).to_string()),
        "file.scanned" => Value::Num(dump.file_scanned as i64),
        "actions" => Value::Num(dump.actions as i64),
        "visible" => Value::Bool(dump.visible),
        "focus" => Value::Text(dump.focus.to_string()),
        _ => return None,
    };
    Some(value)
}

fn evaluate(expr: &str, dump: &StateDump) -> Result<(bool, String), String> {
    let mut parts = expr.splitn(3, char::is_whitespace);
    let name = parts.next().ok_or("empty expression")?;
    let op = parts.next().ok_or("expected an operator")?;
    let expected = parts.next().unwrap_or("").trim();
    let actual = field(dump, name).ok_or_else(|| format!("unknown field {name:?}"))?;
    let (ok, actual_text) = match &actual {
        Value::Num(number) => {
            let expected: i64 = expected
                .parse()
                .map_err(|_| format!("expected a number, got {expected:?}"))?;
            let ok = match op {
                "==" => *number == expected,
                "!=" => *number != expected,
                ">=" => *number >= expected,
                "<=" => *number <= expected,
                ">" => *number > expected,
                "<" => *number < expected,
                _ => return Err(format!("bad numeric operator {op:?}")),
            };
            (ok, number.to_string())
        }
        Value::Text(text) => {
            // Allow quoted literals so `assert query == ""` means empty.
            let expected = expected.trim();
            let expected = if expected.len() >= 2
                && ((expected.starts_with('"') && expected.ends_with('"'))
                    || (expected.starts_with('\'') && expected.ends_with('\'')))
            {
                &expected[1..expected.len() - 1]
            } else {
                expected
            };
            let expected_lower = expected.to_ascii_lowercase();
            let text_lower = text.to_ascii_lowercase();
            let ok = match op {
                "==" => text_lower == expected_lower,
                "!=" => text_lower != expected_lower,
                "contains" => text_lower.contains(&expected_lower),
                "startswith" => text_lower.starts_with(&expected_lower),
                _ => return Err(format!("bad text operator {op:?}")),
            };
            (ok, text.clone())
        }
        Value::Bool(flag) => {
            let expected = matches!(
                expected.to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            );
            let ok = match op {
                "==" => *flag == expected,
                "!=" => *flag != expected,
                _ => return Err(format!("bad boolean operator {op:?}")),
            };
            (ok, flag.to_string())
        }
    };
    Ok((ok, format!("{name} {op} {expected} -> {actual_text}")))
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::App => "app",
        Source::Setting => "setting",
        Source::File => "file",
        Source::Folder => "folder",
        Source::Search => "search",
    }
}

fn status_name(status: ProviderStatus) -> &'static str {
    match status {
        ProviderStatus::Disabled => "disabled",
        ProviderStatus::Unavailable => "unavailable",
        ProviderStatus::Idle => "idle",
        ProviderStatus::Scanning => "scanning",
        ProviderStatus::Partial => "partial",
        ProviderStatus::Ready => "ready",
        ProviderStatus::Error => "error",
    }
}

fn file_source_name(source: FileSourceKind) -> &'static str {
    match source {
        FileSourceKind::Everything => "everything",
        FileSourceKind::Storage => "storage",
        FileSourceKind::Scan => "scan",
        FileSourceKind::Path => "path",
        FileSourceKind::Disabled => "disabled",
    }
}
