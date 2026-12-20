# Workspaces: layout-preview animation (spec)

A small, original animation shown when a layout is applied or the context switches. This is a model only: `apps/workspaces/src/animation.rs` produces frames of rectangles. A future renderer draws them. No art assets, no images, no glass or blur.

## Idea: "shoji"
Each zone of the new layout slides open from its left edge, like a paper sliding door. The zones open one after another, top-left first, with a short stagger. At the same time, each window that will move shows as a ghost rectangle that glides from where it is to its zone. When the doors are fully open, the real windows are already there (the move itself is instant; the animation is a preview layer on top).

## Timing (from `crates/design-tokens` `motion`)
| Token | Value | Use |
|---|---|---|
| `motion.duration.normal` | 200 ms | Total length |
| `decorativeAnimationMaxFps` | 24 | Frames at most every 41.7 ms; with 200 ms that gives frames at 0, 50, 100, 150, 200 ms |
| `motion.easing.standard` | cubic-bezier(0.2, 0, 0, 1) | Door width and ghost position |
| Stagger | 30 ms, shrunk so every door gets at least half the duration | Order of opening |
| `reducedMotion` | 0 ms | One final frame only. The renderer may fade it in (opacity-only) |

Rules from the tokens also apply: no looping, it never delays the action, and it is skippable (the windows have already moved).

## Drawing (renderer, later)
- Zone door: solid surface colour (`themes.*.colors.surface`) with a 1 px `border` outline. When fully open, a 2 px `accent` line along the left edge, like the frame of a shoji door. The whimsical 5 %: the accent line appears only in the last frame.
- Window ghost: `accent` outline at 2 px, no fill, so the user sees where each app is going.
- Nothing is drawn over a fullscreen game: the game-safe check runs first, and a paused switch shows no animation.

## Model API
- `layout_preview(zones, moves, &MotionSpec) -> Vec<PreviewFrame>`, where each frame has `t_ms`, zone rectangles (closed doors have zero width) and ghost rectangles.
- `plan_motion(&plan, &desktop)` builds `moves` from a plan.
- `MotionSpec::default()` holds the token values above. Set `reduced_motion` from Windows' "Animation effects" setting (`SPI_GETCLIENTAREAANIMATION`) in the renderer.

Tests check the frame times, the fps cap, that doors only open and stay inside their zones, that the last frame equals the real layout, and the reduced-motion case.
