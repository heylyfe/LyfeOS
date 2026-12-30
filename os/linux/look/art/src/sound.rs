//! The sounds of the Linux LyfeOS, computed here, so there is no recording of
//! anyone else in them. Four instruments: a plucked string (koto), a struck bowl
//! (rin), a wooden block and a water drop. Good news uses the open notes
//! D G A, bad news the half steps E flat and B flat beside them.

use std::{f32::consts::TAU, fs, io, os::unix::fs::symlink, path::Path};

const RATE: f32 = 48_000.0;
const D: f32 = 293.66;
const E_FLAT: f32 = 311.13;
const G: f32 = 392.0;
const A: f32 = 440.0;
const B_FLAT: f32 = 466.16;

type Sound = Vec<f32>;

/// Name, how loud its loudest moment is, and the names of the sound theme
/// standard and KDE that play it.
type Entry = (&'static str, f32, fn() -> Sound, &'static [&'static str]);

const SOUNDS: &[Entry] = &[
    (
        "sign-in",
        0.7,
        sign_in,
        &["desktop-login", "service-login", "theme-demo"],
    ),
    (
        "sign-out",
        0.55,
        sign_out,
        &["desktop-logout", "service-logout"],
    ),
    (
        "message",
        0.65,
        message,
        &[
            "message-new-instant",
            "message-new-email",
            "message-attention",
            "message-highlight",
            "message-contact-in",
        ],
    ),
    (
        "done",
        0.55,
        done,
        &[
            "dialog-information",
            "battery-full",
            "complete",
            "complete-media-burn",
            "completion-success",
            "outcome-success",
            "network-connectivity-established",
            "game-over-winner",
        ],
    ),
    (
        "question",
        0.6,
        question,
        &[
            "dialog-question",
            "dialog-warning-auth",
            "media-insert-request",
            "window-question",
        ],
    ),
    (
        "warning",
        0.7,
        warning,
        &["dialog-warning", "battery-caution", "suspend-error"],
    ),
    (
        "error",
        0.75,
        error,
        &[
            "dialog-error",
            "dialog-error-serious",
            "dialog-error-critical",
            "battery-low",
            "complete-media-error",
            "outcome-failure",
            "network-connectivity-lost",
            "game-over-loser",
        ],
    ),
    (
        "volume",
        0.25,
        volume,
        &[
            "audio-volume-change",
            "button-pressed",
            "button-pressed-modifier",
            "completion-rotation",
            "completion-partial",
            "message-sent-instant",
        ],
    ),
    (
        "knock",
        0.5,
        knock,
        &[
            "bell",
            "bell-window-system",
            "window-attention",
            "completion-fail",
        ],
    ),
    (
        "plugged-in",
        0.5,
        plugged_in,
        &["device-added", "power-plug"],
    ),
    (
        "unplugged",
        0.5,
        unplugged,
        &["device-removed", "power-unplug", "message-contact-out"],
    ),
    (
        "alarm",
        0.8,
        alarm,
        &["alarm-clock-elapsed", "phone-incoming-call"],
    ),
    ("trash", 0.4, trash, &["trash-empty"]),
    (
        "picture",
        0.55,
        picture,
        &["screen-capture", "camera-shutter"],
    ),
];

pub fn theme(folder: &Path) -> io::Result<()> {
    crate::write(
        &folder.join("index.theme"),
        b"[Sound Theme]\nName=LyfeOS\nComment=Strings, a bowl, wood and water\nInherits=freedesktop\nDirectories=stereo\nExample=theme-demo\n\n[stereo]\nOutputProfile=stereo\n",
    )?;
    let stereo = folder.join("stereo");
    for (name, loudest, play, names) in SOUNDS {
        crate::write(
            &stereo.join(format!("{name}.wav")),
            &wav(&finish(play(), *loudest)),
        )?;
        for other in *names {
            let link = stereo.join(format!("{other}.wav"));
            let _ = fs::remove_file(&link);
            symlink(format!("{name}.wav"), link)?;
        }
    }
    Ok(())
}

fn sign_in() -> Sound {
    let mut out = silence(2.6);
    for (n, note) in [D, G, A, 2.0 * D].into_iter().enumerate() {
        add(&mut out, 0.13 * n as f32, 0.8, &string(note, 1.6));
    }
    add(&mut out, 0.39, 0.45, &bowl(2.0 * D, 2.1));
    out
}
fn sign_out() -> Sound {
    let mut out = silence(1.7);
    for (n, note) in [2.0 * D, A, D].into_iter().enumerate() {
        add(&mut out, 0.15 * n as f32, 0.8, &string(note, 1.2));
    }
    out
}
fn message() -> Sound {
    let mut out = silence(1.1);
    add(&mut out, 0.0, 0.7, &string(2.0 * A, 0.7));
    add(&mut out, 0.1, 1.0, &string(4.0 * D, 0.9));
    out
}
fn done() -> Sound {
    bowl(2.0 * A, 1.5)
}
fn question() -> Sound {
    let mut out = silence(1.0);
    add(&mut out, 0.0, 0.8, &string(G, 0.6));
    add(&mut out, 0.14, 1.0, &string(2.0 * D, 0.8));
    out
}
fn warning() -> Sound {
    let mut out = silence(1.1);
    add(&mut out, 0.0, 1.0, &string(A, 0.6));
    add(&mut out, 0.16, 1.0, &string(B_FLAT, 0.9));
    out
}
fn error() -> Sound {
    let mut out = silence(1.2);
    add(&mut out, 0.0, 0.5, &wood(230.0));
    add(&mut out, 0.0, 1.0, &string(E_FLAT, 0.6));
    add(&mut out, 0.17, 0.5, &wood(190.0));
    add(&mut out, 0.17, 1.0, &string(D / 2.0, 1.0));
    out
}
fn volume() -> Sound {
    wood(880.0)
}
fn knock() -> Sound {
    wood(520.0)
}
fn plugged_in() -> Sound {
    let mut out = silence(0.8);
    add(&mut out, 0.0, 0.8, &water(520.0, 900.0));
    add(&mut out, 0.12, 1.0, &water(780.0, 1400.0));
    out
}
fn unplugged() -> Sound {
    let mut out = silence(0.8);
    add(&mut out, 0.0, 1.0, &water(780.0, 1400.0));
    add(&mut out, 0.12, 0.8, &water(420.0, 700.0));
    out
}
fn alarm() -> Sound {
    let mut out = silence(3.0);
    for at in [0.0, 0.35, 0.7] {
        add(&mut out, at, 1.0, &bowl(2.0 * A, 1.6));
        add(&mut out, at, 0.5, &string(2.0 * D, 0.6));
    }
    out
}
/// Paper: short bursts of soft noise.
fn trash() -> Sound {
    let mut out = silence(0.5);
    let mut noise = Noise(7);
    for (at, long, loud) in [
        (0.0, 0.05, 0.7),
        (0.05, 0.09, 1.0),
        (0.14, 0.06, 0.6),
        (0.2, 0.12, 0.5),
    ] {
        let (mut low, mut lower) = (0.0, 0.0);
        let burst: Sound = tone(long, |t| {
            low += 0.45 * (noise.next() - low);
            lower += 0.08 * (low - lower);
            (low - lower) * (std::f32::consts::PI * t / long).sin().powi(2)
        });
        add(&mut out, at, loud, &burst);
    }
    out
}
/// Two blocks clapped together, as before a play.
fn picture() -> Sound {
    let mut out = silence(0.4);
    add(&mut out, 0.0, 0.7, &wood(1250.0));
    add(&mut out, 0.075, 1.0, &wood(1050.0));
    out
}

/// A plucked string: noise that goes round and loses its edge each time.
fn string(note: f32, long: f32) -> Sound {
    let around = RATE / note - 0.5;
    let length = around as usize;
    let part = around - length as f32;
    let mut noise = Noise(note as u32);
    let mut last = 0.0;
    let mut line: Vec<f32> = (0..=length)
        .map(|_| {
            last += 0.5 * (noise.next() - last);
            last
        })
        .collect();
    let keep = 0.001_f32.powf(1.0 / (note * long));
    let mut at = 0;
    let size = line.len();
    tone(long, |_| {
        let out = line[at];
        let next = line[(at + 1) % size];
        // Between two samples, so that high notes are in tune too.
        let read = out + (1.0 - part) * (next - out);
        let old = std::mem::replace(&mut last, read);
        line[at] = keep * 0.5 * (read + old);
        at = (at + 1) % size;
        out
    })
}
/// A struck bowl: its overtones do not fit the note, and each comes twice,
/// slightly apart, which makes it sway.
fn bowl(note: f32, long: f32) -> Sound {
    tone(long, |t| {
        [
            (1.0, 1.0, 1.0),
            (2.76, 0.32, 0.5),
            (5.4, 0.12, 0.25),
            (8.9, 0.05, 0.12),
        ]
        .into_iter()
        .map(|(times, loud, stays)| {
            let f = note * times;
            let sway = (TAU * f * t).sin() + 0.6 * (TAU * (f + 1.7) * t).sin();
            loud * sway * (-5.5 * t / (long * stays)).exp()
        })
        .sum::<f32>()
            * (t / 0.004).min(1.0)
    })
}
fn wood(note: f32) -> Sound {
    tone(0.16, |t| {
        [(1.0, 1.0, 45.0), (2.57, 0.45, 80.0), (4.3, 0.2, 130.0)]
            .into_iter()
            .map(|(times, loud, fast)| loud * (TAU * note * times * t).sin() * (-fast * t).exp())
            .sum::<f32>()
            * (t / 0.0008).min(1.0)
    })
}
/// A drop: the bubble under it shrinks, so the note climbs.
fn water(from: f32, to: f32) -> Sound {
    let mut turn = 0.0;
    tone(0.25, |t| {
        turn += TAU * (from + (to - from) * (1.0 - (-18.0 * t).exp())) / RATE;
        turn.sin() * (t / 0.003).min(1.0) * (-20.0 * t).exp()
    })
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn silence(seconds: f32) -> Sound {
    vec![0.0; (seconds * RATE) as usize]
}
fn tone(seconds: f32, mut at: impl FnMut(f32) -> f32) -> Sound {
    (0..(seconds * RATE) as usize)
        .map(|n| at(n as f32 / RATE))
        .collect()
}
fn add(out: &mut Sound, at: f32, loud: f32, sound: &[f32]) {
    let start = (at * RATE) as usize;
    let end = out.len().max(start + sound.len());
    out.resize(end, 0.0);
    for (to, from) in out[start..].iter_mut().zip(sound) {
        *to += loud * from;
    }
}

/// A small wooden room around it, the same loudest moment each time, and an end
/// without a click.
fn finish(dry: Sound, loudest: f32) -> Sound {
    let mut wet = dry.clone();
    wet.resize(dry.len() + (0.25 * RATE) as usize, 0.0);
    let mut room = vec![0.0; wet.len()];
    for (length, keep) in [(1423, 0.62), (1777, 0.58), (2137, 0.54), (2539, 0.5)] {
        let mut line = vec![0.0; wet.len()];
        for n in length..wet.len() {
            line[n] = wet[n - length] + keep * line[n - length];
            room[n] += line[n];
        }
    }
    for (to, from) in wet.iter_mut().zip(&room) {
        *to += 0.05 * from;
    }
    // No rumble or standing offset.
    let (mut before, mut out) = (0.0, 0.0);
    for value in &mut wet {
        out = 0.995 * (out + *value - before);
        before = std::mem::replace(value, out);
    }
    let top = wet.iter().fold(0.0_f32, |top, v| top.max(v.abs()));
    let fade = 0.08 * RATE;
    let count = wet.len() as f32;
    for (n, value) in wet.iter_mut().enumerate() {
        *value *= loudest / top * ((count - 1.0 - n as f32) / fade).min(1.0);
    }
    wet
}

fn wav(sound: &[f32]) -> Vec<u8> {
    let bytes = sound.len() as u32 * 2;
    let rate = RATE as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16_u32.to_le_bytes());
    out.extend([1, 0, 1, 0]); // Plain samples, one channel.
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for value in sound {
        out.extend(((value * 32767.0) as i16).to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_and_ends_in_silence() {
        let mut names = Vec::new();
        for (name, loudest, play, others) in SOUNDS {
            let sound = finish(play(), *loudest);
            assert!(sound.iter().all(|v| v.is_finite()), "{name}");
            let top = sound.iter().fold(0.0_f32, |top, v| top.max(v.abs()));
            assert!(
                top > 0.7 * loudest && top <= loudest * 1.001,
                "{name}: {top}"
            );
            assert!(sound.len() as f32 / RATE < 3.5, "{name}");
            assert_eq!(*sound.last().unwrap(), 0.0, "{name}");
            names.push(*name);
            names.extend(*others);
        }
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(all, names.len(), "two sounds for one name");
    }

    /// How often it crosses zero upwards tells the note.
    #[test]
    fn strings_are_in_tune() {
        for note in [D, 2.0 * A, 4.0 * D] {
            let sound = string(note, 1.0);
            let near = |shift: usize| -> f32 {
                sound[..20_000]
                    .iter()
                    .zip(&sound[shift..])
                    .map(|(a, b)| a * b)
                    .sum()
            };
            let around = (RATE / note).round() as usize;
            let best = (around - 6..around + 7)
                .max_by(|a, b| near(*a).total_cmp(&near(*b)))
                .unwrap();
            assert!(best.abs_diff(around) <= 1, "{note}: {best} for {around}");
        }
    }
}
