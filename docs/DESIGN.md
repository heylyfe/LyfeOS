# Design

Token reference and the framework-neutral tokens package (JSON + Rust, WCAG-checked): [docs/design](design/README.md).

Functional names, no codenames. Whimsical not childish, artistic not cluttered. Solid surfaces, original icons, static art, selective asymmetry. Cats rare and optional. No glass, blur or perpetual animation. Test accessibility and rendering cost.

## Approved Explorer palette (owner-approved 2026-12-19)
These are the values Explorer uses. For every other app the shared base colours are the ones in ROADMAP.md and `crates/design-tokens` (Sky #A6C9F5, Paper #F5F5F2, Ink #17171B); where the two differ, those win (owner decision 2026-12-22).

Sakura #EBC9DD, Lavender #D8CEF4, Sky #C3DDF8, Mint #C8E7D8, Peach #F5D5C2, Butter #F6E8B4, Periwinkle #BFC8F2 (pastel fills, category cards, soft selections); Paper #F7F5FA (surfaces); Cobalt #1845F5 (default accent), Ink #242536 (text), Slate #747B91 (muted text), Rose #CB758D (danger/accents). Pastel tones are fills and large graphics only - text tokens use Ink/Slate derivatives that meet WCAG AA (enforced by palette::tests in apps/explorer/src/palette.rs). Theme accents selectable (Cobalt, Rose, Periwinkle, Slate); designed dark and high-contrast variants (no lightness inversion). Reference aesthetic: soft pastel modern Files app; static surfaces, optional cached gradients, no blur, no continuous rendering - the Explorer renders on demand only.

## Explorer layout (approved)
Integrated titlebar tab strip with rounded active tab; single navigation row with back/forward/up/refresh, interactive breadcrumb trail (path editable on demand via the address field), and rounded search with placeholder - no duplicate path row; compact command bar with generous spacing; modern sidebar with rounded active pill; soft rounded selections; native shell file icons extracted asynchronously and cached; home page on fresh launch with pastel quick-access category cards (Desktop, Downloads, Documents, Pictures, Projects, Music - only paths that actually exist, user-configurable pins), real drive usage cards, and opt-in local recent files (disabled by default, no fabricated data).

## ASCII artwork and startup
Use expressive, detailed character art, dithering and experimental typography; small cats remain welcome but rare. Shared theme-aware artwork library, original/licensed assets, cached static compositions and optional short animations. Startup concept: terminal-inspired LyfeOS presentation with Bloom (pink blooming rose on black), Dream (cobalt celestial art), and Cat (detailed feline art) presets. Show only genuine system status. Precompute frames, cap decorative animation at 24 FPS, allow immediate skip and reduced motion, never delay sign-in, stop rendering on dismissal. Preserve native Windows authentication; decorative UI must never collect passwords or mimic a trusted credential prompt. Prototype independently before evaluating supported integration.
