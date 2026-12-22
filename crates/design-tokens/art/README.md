# ASCII pictures

Crane (Mail), fan (Preview), bell (Media) and cat (Launcher). Shown only in
empty windows through `design_tokens::ui::art`.

- **Drawings:** our own, in the `.svg` files. Nothing traced or copied.
- **Turned into text with:** [Grainrad](https://grainrad.com/) v1.0.2 on
  2026-12-22, effect ASCII, scale 2, standard characters, export Text. It ran
  in the browser; none of its code is in LyfeOS.
- **Terms:** Grainrad shows no licence or terms page. Its
  [About page](https://grainrad.com/about) says the tool is free.

To make one again: export the `ink` and `rose` groups of the SVG as two
538 x 432 PNGs on black, run both through Grainrad, blank the ink where rose
has a letter, then cut the same empty border off both. The test
`ascii_art_fits_its_space_or_stays_out` checks the pair.
