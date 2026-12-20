# Syntax colours

Code, config and log views colour text by **scope**, like a code editor. The colours live in
[`design-tokens.json`](../../crates/design-tokens/design-tokens.json) under `themes.<theme>.syntax`
(light, dark, high contrast), and the terminal schemes under `terminal.dark` / `terminal.light`.
`cargo test` in `crates/design-tokens` enforces every rule on this page.

Rules:

- Every scope is at least **4.5:1** on the theme's background and surfaces (**7:1** in high contrast).
- Comment, keyword, function, type, string, number, constant, macro and property are distinct colours.
- Hues come from the palette: lilac keywords, sky/cobalt functions, asagi (浅葱, blue-green) types,
  mint strings, peach numbers, sakura constants, yamabuki (山吹, gold) headings and warnings.
  Solid colours only; no glow, gradient or transparency.
- Colour is never the only signal: errors and warnings keep their text labels.

## Scopes (lowest contrast across the theme's surfaces)

| Scope | Light | Dark | High contrast |
|---|---|---|---|
| text | `#17171B` 16.4:1 | `#F5F5F2` 12.3:1 | `#FFFFFF` 21.0:1 |
| comment | `#565D6D` 6.0:1 | `#949BAB` 4.8:1 | `#C8CCD6` 13.1:1 |
| keyword | `#6B3FB8` 6.3:1 | `#C4B5ED` 7.2:1 | `#D9CCFF` 14.0:1 |
| function | `#1845F5` 6.0:1 | `#A6C9F5` 7.9:1 | `#A6C9F5` 12.3:1 |
| variable | `#2B2B33` 12.9:1 | `#E8E4DC` 10.6:1 | `#FFFFFF` 21.0:1 |
| type (classes, structs) | `#0B6E78` 5.5:1 | `#8FD3D9` 8.0:1 | `#8FF0F5` 16.0:1 |
| string | `#1E7A46` 4.9:1 | `#A8DDB5` 8.8:1 | `#9EF0B5` 15.6:1 |
| number | `#A4501A` 5.1:1 | `#F5B98E` 7.8:1 | `#FFC79A` 13.9:1 |
| constant | `#B0305C` 5.6:1 | `#F2C4D8` 8.8:1 | `#FFC2DA` 14.0:1 |
| operator | `#4A4F5C` 7.5:1 | `#A6ADBD` 6.0:1 | `#F5F5F2` 19.2:1 |
| macro / attribute | `#8A2FA0` 6.4:1 | `#E3A6F0` 7.0:1 | `#F0C2FA` 13.8:1 |
| property (fields, keys, flags) | `#2F4FB0` 6.7:1 | `#C2CDF2` 8.5:1 | `#C8D4FF` 14.3:1 |
| heading | `#7A5200` 6.3:1 | `#F2CC6B` 8.7:1 | `#FFE08A` 16.3:1 |
| link | `#1845F5` 6.0:1 | `#A6C9F5` 7.9:1 | `#A6C9F5` 12.3:1 |
| error | `#C0283F` 5.3:1 | `#F28B95` 5.7:1 | `#FF9AA8` 10.4:1 |
| warning | `#7A5200` 6.3:1 | `#F2CC6B` 8.7:1 | `#FFE08A` 16.3:1 |
| success | `#1E7A46` 4.9:1 | `#8FD4A4` 7.8:1 | `#9EF0B5` 15.6:1 |

## Terminal schemes

`LyfeOS Dark` and `LyfeOS Light` map the scopes onto the 16 ANSI colours (red = error,
green = success, yellow = warning, blue = function, purple = keyword, cyan = type,
bright black = comment). Every slot keeps 4.5:1 on the background except the slots that
programs use as backgrounds (`black` in dark; `white`, `brightWhite` in light).
The Terminal app prints them for Windows Terminal, WezTerm and Alacritty; see
[apps/terminal/README.md](../../apps/terminal/README.md#colour-schemes).

## Using them

- Rust views: [`crates/syntax-highlight`](../../crates/syntax-highlight/README.md) turns Rust, JSON,
  TOML, shell, PowerShell and Markdown into scoped spans, and renders 24-bit ANSI or HTML.
- Other stacks: read `themes.<theme>.syntax.<scope>` from the JSON file.
