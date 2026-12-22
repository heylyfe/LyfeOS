# ASCII pictures

One set, shown only in empty windows through `design_tokens::ui::art`. Each
picture shows what its app does, with the same light from the left, one rose
part and one small movement that loops.

| Picture | App | Movement |
|---|---|---|
| envelope | Mail | a stamped letter slides in and out |
| picture | Preview | the sun sets and rises beside Mount Fuji |
| record | Media | the record turns |
| cat | Launcher, nothing found | a beckoning cat (maneki-neko) waves and blinks |

- **Drawings:** our own, in `drawings.js` (SVG shapes, one entry per frame).
  Nothing traced or copied. The script is not part of any build.
- **Turned into text with:** [Grainrad](https://grainrad.com/) v1.0.2 on
  2026-12-22, effect ASCII, scale 2, standard characters, export Text. It ran
  in the browser; none of its code is in LyfeOS.
- **Terms:** Grainrad shows no licence or terms page. Its
  [About page](https://grainrad.com/about) says the tool is free.

To make one again: draw the `ink` and `rose` part of every frame as 538 x 432
PNGs on black (view box 440 x 352; `size` in the script has the cat's own), run each through Grainrad, blank the ink
where rose has a letter, cut the same empty border off all of them, and join
the frames with a line `~`. The playing order is in `src/ui/art.rs`. The test
`ascii_art_fits_its_space_or_stays_out` checks the result.
