//! Two things that make a PC slower than what was paid for, and that nothing
//! else tells: memory below its speed, and a screen below its refresh rate.
//! This only reads. The person changes it, in the BIOS or in Windows Settings.

/// One memory stick, as the BIOS describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stick {
    /// In MT/s, as shops print it. 0 when the BIOS does not say.
    pub now: u32,
    /// The most the BIOS says it can do.
    pub most: u32,
    /// What is printed on it, such as `F5-6000J3038F16G`.
    pub part: String,
    ddr: u8,
}

/// Reads the sticks from the tables of the BIOS (SMBIOS, structure 17). The
/// bytes come from outside, so every step may find less than it expects.
pub fn sticks(tables: &[u8]) -> Vec<Stick> {
    let mut found = Vec::new();
    let mut rest = tables;
    while let [kind, length, ..] = *rest {
        let Some(own) = rest.get(..usize::from(length)).filter(|own| own.len() >= 4) else {
            break;
        };
        // Its words follow, each ended by a zero, and one more zero at the end.
        let words = &rest[own.len()..];
        let Some(end) = words.windows(2).position(|two| two == [0, 0]) else {
            break;
        };
        let number = |at: usize| match own.get(at..at + 2) {
            Some(two) => u32::from(u16::from_le_bytes([two[0], two[1]])),
            None => 0,
        };
        // An empty slot has size 0.
        if kind == 17 && number(0x0C) != 0 {
            // 65535: the real number is in a longer field.
            let speed = |at: usize, long: usize| match number(at) {
                0xFFFF => number(long) | (number(long + 2) & 0x7FFF) << 16,
                speed => speed,
            };
            let part = own.get(0x1A).and_then(|index| {
                let words = words[..end].split(|byte| *byte == 0);
                words.into_iter().nth(usize::from(*index).checked_sub(1)?)
            });
            found.push(Stick {
                now: speed(0x20, 0x58),
                most: speed(0x15, 0x54),
                part: String::from_utf8_lossy(part.unwrap_or_default())
                    .trim()
                    .into(),
                ddr: own.get(0x12).copied().unwrap_or(0),
            });
        }
        if kind == 127 {
            break;
        }
        rest = &words[end + 2..];
    }
    found
}

impl Stick {
    /// The speed it is sold for. With EXPO off, the BIOS often names only the
    /// slow standard speed, so the number printed on the stick counts too.
    fn sold_for(&self) -> u32 {
        let range = match self.ddr {
            0x1A => 2133..=5400,  // DDR4
            0x22 => 4800..=10000, // DDR5
            _ => return self.most,
        };
        let part = self.part.to_uppercase();
        // Kingston leaves two zeros out: KF560C30 is 6000.
        let short = part
            .strip_prefix("KF")
            .and_then(|rest| rest.get(1..3)?.parse().ok());
        let short = short.map(|hundreds: u32| hundreds * 100);
        let runs = part.split(|c: char| !c.is_ascii_digit());
        let printed = runs
            .filter(|run| run.len() == 4)
            .filter_map(|run| run.parse().ok());
        let round = |speed: &u32| range.contains(speed) && [0, 33, 66].contains(&(speed % 100));
        let printed = short.into_iter().chain(printed).find(round);
        self.most.max(printed.unwrap_or(0))
    }
}

/// A line for the page: what is so, what to do, and whether all is well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub name: String,
    pub hint: String,
    pub good: bool,
}

pub fn memory(sticks: &[Stick]) -> Finding {
    // All sticks run at the speed of the slowest.
    let now = sticks.iter().map(|stick| stick.now).min().unwrap_or(0);
    let can = sticks.iter().map(Stick::sold_for).min().unwrap_or(0);
    if now == 0 {
        return Finding {
            name: "Memory: this PC does not say its speed".into(),
            hint: "Task Manager, Performance, Memory may show it".into(),
            good: true,
        };
    }
    // 5986 is 6000 to a shop.
    if now + now / 50 >= can {
        return Finding {
            name: format!("Memory runs at {now} MT/s"),
            hint: "That is the speed it is sold for".into(),
            good: true,
        };
    }
    Finding {
        name: format!("Memory runs at {now} MT/s, but is sold for {can}"),
        hint: "Restart, open the BIOS and turn on EXPO or XMP. Turn it off again if the PC crashes"
            .into(),
        good: false,
    }
}

/// `best` is the highest rate at the size the screen has now.
pub fn screen(name: &str, now: u32, best: u32) -> Finding {
    // 59 is Windows' name for 59.94, which is 60 to everyone else.
    let good = now + 1 >= best;
    Finding {
        name: if good {
            format!("{name} runs at {now} Hz")
        } else {
            format!("{name} runs at {now} Hz, but can do {best}")
        },
        hint: if good {
            "That is the most it can do at this size".into()
        } else {
            "In Windows' page, set the refresh rate to the highest number".into()
        },
        good,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(ddr: u8, now: u16, most: u16, part: &str) -> Vec<u8> {
        let mut own = vec![0; 0x5C];
        own[0] = 17;
        own[1] = 0x5C;
        own[0x0C] = 1;
        own[0x12] = ddr;
        own[0x15..0x17].copy_from_slice(&most.to_le_bytes());
        own[0x1A] = 2;
        own[0x20..0x22].copy_from_slice(&now.to_le_bytes());
        own.extend(format!("DIMM A2\0{part}  \0\0").bytes());
        own
    }

    fn found(ddr: u8, now: u16, most: u16, part: &str) -> (bool, u32) {
        let mut tables = vec![0, 4, 0, 0, b'x', 0, 0];
        tables.extend(stick(ddr, now, most, part));
        tables.extend([127, 4, 0, 0, 0, 0]);
        let sticks = sticks(&tables);
        assert_eq!(sticks[0].part, part);
        (memory(&sticks).good, sticks[0].sold_for())
    }

    #[test]
    fn memory_below_its_speed_is_told() {
        assert_eq!(found(0x22, 4800, 4800, "F5-6000J3038F16G"), (false, 6000));
        assert_eq!(found(0x22, 6000, 4800, "F5-6000J3038F16G"), (true, 6000));
        assert_eq!(found(0x22, 4800, 4800, "CMK32GX5M2B6000C30"), (false, 6000));
        assert_eq!(found(0x22, 4800, 4800, "KF560C30-16"), (false, 6000));
        assert_eq!(found(0x1A, 2133, 2133, "KF3200C16D4/8GX"), (false, 3200));
        // Nothing to go by is no reason to alarm anyone.
        assert_eq!(found(0x22, 5600, 5600, "CT16G56C46U5"), (true, 5600));
        assert_eq!(found(0x22, 5600, 5600, "2026-1234"), (true, 5600));
        assert!(memory(&[]).good);
    }

    #[test]
    fn damaged_tables_never_panic() {
        let whole = [stick(0x22, 4800, 6000, "A"), stick(0x22, 4800, 6000, "B")].concat();
        assert_eq!(sticks(&whole).len(), 2);
        for end in 0..whole.len() {
            sticks(&whole[..end]);
            let mut odd = whole.clone();
            odd[end] ^= 0xFF;
            sticks(&odd);
        }
    }

    #[test]
    fn a_slow_screen_is_told() {
        assert!(!screen("Screen", 60, 144).good);
        assert!(screen("Screen", 59, 60).good);
        assert!(screen("Screen", 144, 144).good);
    }
}
