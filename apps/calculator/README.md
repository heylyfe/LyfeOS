# Calculator

Offline Standard and Scientific calculator with a native button keypad, full keyboard expression input, session memory, and a session history list. It uses `daily-core` for evaluation and `design-tokens` for solid light/dark/high-contrast surfaces and original generated icons.

**Nothing has run on Windows.** The keypad, focus appearance, font rendering, DPI, and high-contrast behavior need the [owner test](../../docs/calculator/OWNER-TEST.md).

## Run

```powershell
cargo build --locked --release --manifest-path apps/calculator/Cargo.toml
.\apps\calculator\target\release\calculator.exe
```

`setup-component.json` installs `calculator.exe` as the independent per-user `calculator` component with no optional shell features.

## Keypad and keyboard

- Standard keys: 0–9, decimal, `+ - x / %`, `=`, `C`, Back, parentheses, and `+/-`.
- Memory: M+ adds the current value, M- subtracts it, and MR recalls it. Memory and history last only for the current process.
- Scientific mode adds sin, cos, tan, sqrt, power, pi, e, ln, exp, and abs keys. Functions use radians.
- Type expressions directly, including function names. Enter or `=` evaluates, Backspace deletes, Esc or Delete clears, and F2 switches mode. Tab reaches the keypad and history; arrow keys select history entries to recall them.
- Type `convert <category> <value> <from> <to>` and press Enter for offline length, mass, temperature, time, data, speed, or volume conversions. Conversion results use the same session history; currency conversion is unavailable.
- Keys are 52 px at 96 DPI (never below 48 px), with an 8 px radius and a 2 px focus ring. `=` uses the accent fill; the mode button carries a rose shiori that never covers its label.

Percent is postfix division by 100: `50%` is `0.5` and `200+10%` is `200.1`; it is not a contextual “percent of the left operand” calculator. Standard arithmetic is exact within `rust_decimal` range; Scientific functions are approximate.

CLI examples:

```powershell
.\calculator.exe 0.1 + 0.2
.\calculator.exe sci sqrt(9)
.\calculator.exe convert length 12 in ft
```

No files, cloud, currency rates, telemetry, admin features, glass, blur, or animation are used. Dependencies and licenses are in [SBOM.md](SBOM.md).
