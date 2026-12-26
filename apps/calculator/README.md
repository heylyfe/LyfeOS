# Calculator

Offline Standard, Scientific, and Programmer calculator with a native button keypad, full keyboard expression input, session memory, and a session history list. It uses `daily-core` for evaluation and `design-tokens` for solid light/dark/high-contrast surfaces and original generated icons.

**Nothing has run on Windows.** The keypad, focus appearance, font rendering, DPI, and high-contrast behavior need the [owner test](../../docs/calculator/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/calculator/Cargo.toml
.\apps\calculator\target\release\calculator.exe
```

`setup-component.json` installs it as `calculator-app.exe` (Windows has a `calculator.exe`), as the independent per-user `calculator` component with no optional shell features.

## Sums page

Press **Page**, or run `calculator.exe page`, for a page of sums with the answer to each line beside it. Every line stays, so you can change a number later and the rest follows.

- Name a value: `rent = 850`, then `rent + 10%`. A label works too: `Food: 320 + 45`.
- `total` adds the lines above it up to the last empty line, `average` averages them, and `ans` is the line before.
- `5 km in mi` converts units. Amounts may carry €, $ or £, and French numbers such as `1 250,50` work. Currencies are not converted.
- Click an answer to copy it. A line starting with `#` is a heading; words without a sum stay plain notes.
- The page saves itself to `%APPDATA%\LyfeOS\Daily\sums.txt`. A file that can't be read is never written over.

The idea comes from Heynote and NoteCalc; no code from them is used.

## Keypad and keyboard

- Standard keys: 0–9, decimal, `+ - x / %`, `=`, `C`, Back, parentheses, and `+/-`.
- Memory: M+ adds the current value, M- subtracts it, and MR recalls it. Memory and history last only for the current process.
- Scientific mode adds sin, cos, tan, sqrt, power, pi, e, ln, exp, and abs keys. Angles are degrees; the **Deg** button switches to radians (**Rad**).
- Programmer mode uses checked unsigned 64-bit values, `0x`/`0b`/`0o` literals, `& | ^ ~ << >>`, and checked arithmetic. The base button cycles Hex, Dec, Oct, and Bin and reformats the last result; overflow, negative values, division by zero, and shifts ≥64 are errors.
- **Mini** opens a compact always-on-top Standard keypad and hides history. It is off by default, is not persisted, and restores the previous mode when **Full** is selected.
- **Copy** or `Ctrl+Alt+C` (change it in Settings, Shortcuts) copies the last evaluated result in the selected base; `Ctrl+C` also works while the window is focused. A hotkey conflict is reported and never overridden.
- Type expressions directly, including function names. Enter or `=` evaluates, Backspace deletes, Esc or Delete clears, and F2 cycles Standard → Scientific → Programmer. Tab reaches the keypad and history; arrow keys select history entries to recall them.
- Type `convert <category> <value> <from> <to>` and press Enter for offline length, mass, temperature, time, data, speed, or volume conversions. Conversion results use the same session history; currency conversion is unavailable.
- Keys are 52 px at 96 DPI (never below 48 px), with an 8 px radius and a 2 px focus ring. `=` uses the accent fill; the mode button carries a rose shiori that never covers its label.

Percent works as on a pocket calculator: `200+10%` is `220` and `200-10%` is `180`; on its own `50%` is `0.5`, and `200*10%` is `20`. Standard arithmetic is exact within `rust_decimal` range; Scientific functions are approximate.

CLI examples:

```powershell
.\calculator.exe 0.1 + 0.2
.\calculator.exe sci sin(30)
.\calculator.exe sci --radians cos(pi)
.\calculator.exe convert length 12 in ft
.\calculator.exe prog --base bin 0xF0 ^ 0xFF
```

Apart from the sums page there are no files. No cloud, currency rates, telemetry, admin features, glass, blur, or animation are used. Dependencies and licenses are in [SBOM.md](SBOM.md).
