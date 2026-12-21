# Sketch roadmap

Phase A is the current draft: a local CPU painting core and thin Win32 host. Later phases are planning scope only; none of the features below is implemented in this pull request.

## Phase B — deeper painting workflow

- Reference panel: pin images, optional always-on-top placement, and colour picking from the reference.
- Perspective rulers: one-, two-, and three-point rulers with snapping.
- Brush editor UI with live preview; editable dynamics curves beyond JSON.
- Texture/grain brushes and smudge/blend brushes.
- Layer masks.
- Adjustment filters: levels, curves, HSV, blur, and sharpen.
- Text tool.
- Wintab support alongside Windows Ink pointer input. Wintab is explicitly out of Phase A.
- Read-only PSD import.
- 16-bit colour.

Phase B entry requires owner evidence from Phase A: physical pen pressure/tilt response, latency, idle CPU, memory behavior, OpenRaster interoperability, and accessibility results.

## Phase C — animation and pixel art

- Animation timeline with frames, onion skin, and GIF/APNG export, informed by Aseprite and Procreate Dreams workflows without copying code or assets.
- Pixel-art mode: indexed palette, pixel-perfect lines, and tile preview.
- Colour harmony picker.
- Gradient map.
- QuickShape: hold at the end of a stroke to snap to a line or ellipse, similar in spirit to Procreate QuickShape.
- Canvas recording to a timelapse.

## Phase D — measured platform integration

- GPU canvas via wgpu only after CPU limits are measured and a GPU path is justified. AMD/Radeon is the target; CUDA is not assumed.
- JARVIS voice commands such as “new layer” and “undo”, with explicit permission boundaries and no background listening added implicitly.
- LyfeOS Clipboard and Preview integration.
- Optional per-user “Open with Sketch” file association through Setup. HKCU only; never HKLM and never a default-browser or shell replacement.

## Evidence gates for every later phase

- Keep the headless core tested on Linux and the Windows host thin.
- Record physical Windows hardware, sample counts, warm/cold timings, peak memory, and idle CPU before making performance claims.
- Preserve OpenRaster compatibility and recovery safety.
- Retain solid design-token surfaces, original code-drawn icons, keyboard operation, high contrast, reduced motion, and zero rendering while idle.
- Audit every new dependency and asset for provenance, licence, notices, and necessity before adding it.
