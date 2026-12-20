# Shared UI framework evaluation

- **Status:** research and a recommendation shortlist only; **no framework is selected**.
- **Research cutoff:** 2026-12-20 (UTC).
- **Performance status:** **unmeasured on LyfeOS and on the target PC**. No benchmark app or result data is included in this document.

This evaluation covers WinUI 3, WPF, egui, Slint, iced, and Win32 with Direct2D/DirectWrite for the shared LyfeOS UI. It uses the roadmap criteria: rendering performance, memory, startup time, native Windows integration, accessibility and screen readers, DPI scaling, developer experience, packaging, long-term maintenance, and licence. The existing use of Rust elsewhere in LyfeOS is not treated as evidence that a Rust UI will be smaller, faster, or cheaper to maintain.

## 1. Recommendation shortlist

The shortlist is unordered and is a plan for eliminating uncertainty, not a weighted score or final pick.

| Disposition | Option | Reason to investigate | Gate that can remove it |
|---|---|---|---|
| **Benchmark first** | **WinUI 3** | Current Microsoft-native XAML stack; documented built-in accessibility for standard XAML controls and automatic per-display scaling.[^winui-access][^winui-dpi] | Startup/memory/package cost is unacceptable, custom token styling is too costly, or the Narrator/DPI passes fail. |
| **Benchmark first** | **WPF on modern .NET** | Mature XAML controls and `AutomationPeer` infrastructure, with Win32 interoperability and self-contained .NET publishing.[^wpf-access][^wpf-interop][^dotnet-deploy] | Startup/memory cost is unacceptable, per-monitor behavior requires too much custom work, or the Narrator/DPI passes fail. Do not substitute legacy .NET Framework WPF. |
| **Benchmark first** | **egui + eframe + AccessKit** | Permissive licence, wgpu backend, documented AccessKit integration enabled by default in native eframe, and logical-point scaling APIs.[^egui-repo][^egui-access][^egui-dpi] | Narrator, keyboard, IME, mixed-DPI, reduced-motion, or idle-rendering behavior is not acceptable; 0.x API churn is too costly. |
| **Conditional** | **Slint** | Declarative UI, compiled `.slint` markup, stable 1.x API claim, selectable renderers, live-preview tooling, and default accessibility integration.[^slint-repo][^slint-access] | The owner does not accept the chosen licence and its obligations, or Narrator/DPI/reduced-motion passes fail. Benchmark only after the licence route is recorded. |
| **Reference baseline only** | **Win32 + Direct2D/DirectWrite** | Maximum Windows API control and an OS-provided rendering path; useful for a lower-level comparison.[^direct2d] | Not a shortlist candidate for the first shared-UI implementation unless the owner accepts owning layout, controls, keyboard behavior, DPI handling, and UI Automation providers.[^uia-providers] |
| **Defer** | **iced** | Active repository and interesting wgpu/DX12 and software renderer architecture.[^iced-repo] | Upstream accessibility issue #552 remains open, and the project describes itself as experimental.[^iced-access] Re-evaluate only after released upstream accessibility support passes Narrator. |

**Default decision:** spend the first full benchmark pass on WinUI 3, WPF, and egui. Slint is a fourth, conditional pass; Win32/Direct2D is optional and iced is not part of the initial implementation effort. This is not a preference for C# or Rust: it reflects the current accessibility evidence and implementation risk.

## 2. Evidence rules and comparison summary

Labels used below have distinct meanings:

- **Documented** means a primary Microsoft, framework, or repository source describes a capability. It does not prove that LyfeOS uses it correctly.
- **Unmeasured** means no LyfeOS benchmark exists. No numeric performance winner is inferred from architecture, language, or vendor marketing.
- **Unknown** means this research did not find adequate primary evidence for the pinned version. It is a test item, not a claim that the capability is absent.
- **Inference** identifies an engineering consequence of the documented architecture.

All startup, memory, CPU/GPU, frame-time, and power values are **unmeasured** until the plan in section 6 is run on the target Windows PC.

| Option | Accessibility and DPI evidence | Main integration risk | Performance evidence | Research disposition |
|---|---|---|---|---|
| WinUI 3 | Standard XAML controls have built-in basic accessibility; custom controls need automation peers. WinUI scales automatically for each display.[^winui-access][^winui-dpi] | Windows App SDK runtime/servicing and packaging choices; C# to shared-Rust-core boundary. | **Unmeasured** | Benchmark first |
| WPF | Standard controls include much of the `AutomationPeer` work; custom controls need more. Device-independent units do not eliminate per-monitor work.[^wpf-access][^wpf-dpi] | Manifest/DPI behavior, HWND airspace, runtime size, and C# to shared-Rust-core boundary. | **Unmeasured**; record the actual rendering tier.[^wpf-render] | Benchmark first |
| egui | AccessKit exposes a widget tree and Windows adapter implements UI Automation; custom widgets need explicit information. Points and `native_pixels_per_point` are documented.[^egui-access][^accesskit][^egui-dpi] | Custom Windows behavior, AccessKit feature gaps, virtualization, repaint policy, and mixed-DPI backend behavior. | **Unmeasured** | Benchmark first, accessibility gate |
| Slint | Accessibility feature is enabled by default; custom components should declare role, label, and actions. Logical pixels and scale-factor change events are documented.[^slint-access][^slint-dpi] | Licence route, renderer selection, custom Windows behavior, and actual screen-reader quality. | **Unmeasured** | Conditional |
| iced | Upstream accessibility issue remains open; Windows per-monitor guidance was not verified in this research.[^iced-access] | Experimental API and accessibility work would become LyfeOS-owned risk. | **Unmeasured** | Defer |
| Win32 + Direct2D | Standard Win32 controls have Microsoft providers; custom controls require providers. Direct2D uses DIPs, but the application must declare and handle DPI awareness.[^uia-providers][^direct2d-dpi] | Highest control-layer ownership and maintenance cost. | **Unmeasured** | Optional reference baseline |

## 3. Findings by option

### 3.1 WinUI 3

- **Rendering performance — Unmeasured.** Microsoft describes hardware-optimized rendering, but that is not a LyfeOS benchmark. The static-surface design avoids blur, live shaders, and perpetual animation; composition cost still needs measurement on the RX 9060 XT.[^winui-overview]
- **Memory — Unmeasured.** Measure the XAML visual tree, Windows App SDK, .NET runtime, and app-local versus shared-runtime deployment separately. No memory advantage is assumed for either deployment mode.
- **Startup time — Unmeasured.** Measure process start to first presented frame and to interactive readiness, including runtime initialization, XAML loading, token parsing, and fixture creation. Any single-file extraction must be reported separately rather than hidden in a folder-based benchmark.[^winui-deploy]
- **Native Windows integration — Documented.** WinUI 3 is part of the Windows App SDK and targets current Windows desktop APIs.[^winui-overview] **Inference:** a C# UI still needs a versioned IPC or FFI boundary to a Rust shared core; that boundary is not covered by a UI-only benchmark.
- **Accessibility and screen readers — Documented foundation, LyfeOS pass unmeasured.** XAML controls provide built-in keyboard and assistive-technology support; custom controls need suitable automation peers, and hosted DirectX content is not accessible by default.[^winui-access] Contrast-token tests do not replace a Narrator pass.
- **DPI scaling — Documented foundation, mixed-DPI pass unmeasured.** Microsoft states that WinUI applications scale automatically for each display.[^winui-dpi] The 125%/150% and monitor-to-monitor tests remain mandatory.
- **Developer experience — Documented.** XAML with C# or C++, NuGet delivery, and Windows App SDK APIs provide a Windows-focused development model.[^winui-overview] Token templates, custom control peers, and the Rust-core boundary are the likely LyfeOS-specific costs; their effort is **unmeasured**.
- **Packaging — Documented, size unmeasured.** Framework-dependent and self-contained deployment are distinct from packaged and unpackaged distribution. Self-contained WinUI also requires self-contained .NET for a fully app-local .NET app, and some APIs have additional package requirements.[^winui-deploy] Record output bytes, file count, prerequisites, and first-launch behavior.
- **Long-term maintenance and licence — Documented with a servicing gate.** The inspected Windows App SDK `v2.7.2` tag is `85b42a60c2753e832d032b926752346c45736c93`; its repository licence is MIT.[^winui-license] Microsoft listed 2.7.2 as the current stable release at the cutoff and requires latest patches for support; its servicing table listed the relevant 2.0 train as ending 2027-04-29. Recheck the exact train and date before adoption rather than treating 2.7 as an LTS label.[^winui-servicing] Runtime binaries and NuGet dependencies also require notice/SBOM review.

### 3.2 WPF on modern .NET

- **Rendering performance — Unmeasured.** WPF exposes rendering tiers from software to hardware acceleration; the tier and actual cost on the RX 9060 XT are unknown until logged.[^wpf-render] Do not infer frame rate from the presence of a dedicated GPU.
- **Memory — Unmeasured.** Measure the .NET Windows Desktop runtime, WPF visual tree, render resources, and self-contained publish folder. “Managed” is not accepted as proof of higher memory use.
- **Startup time — Unmeasured.** Measure runtime/JIT, XAML, token parsing, fixture creation, and first presentation. Readiness and first frame must be separate marks.
- **Native Windows integration — Documented with constraints.** WPF uses a top-level `HWND`/`HwndSource` and supports Win32 hosting, but mixed rendering has airspace, clipping, transform, and input restrictions.[^wpf-interop] A C# to Rust-core IPC/FFI boundary remains separate work.
- **Accessibility and screen readers — Documented foundation, LyfeOS pass unmeasured.** Microsoft states that standard WPF controls include much of the programmatic-access work through `AutomationPeer`; custom controls require additional implementation and verification.[^wpf-access]
- **DPI scaling — Documented foundation with application work.** WPF uses device-independent units, but Microsoft's current best-practices page does not group WPF with WinUI's automatic per-display scaling.[^wpf-dpi] Use a correct PerMonitorV2 manifest and verify `WM_DPICHANGED`, layout, fonts, and bitmap assets at 125%/150% and across monitors.
- **Developer experience — Documented.** XAML, data binding, a large control library, and .NET tooling are available; custom automation peers, DPI behavior, interop, and deployment choices still require prototype effort. That effort is **unmeasured**.
- **Packaging — Documented, size unmeasured.** Modern .NET supports framework-dependent and self-contained publishing; self-contained output includes the runtime and dependencies.[^dotnet-deploy] Use modern .NET, not .NET Framework, and record the Windows Desktop runtime and all native assets in the publish output.
- **Long-term maintenance and licence — Documented with a support-track choice.** The WPF repository is MIT-licensed.[^wpf-license] Tags inspected were `v11.0.1` (`e393edb7acbe5f12e537a2f59844b466c78c6304`) and `v10.0.16` (`a31f4dd281622c75464ce01118524b3f0fae2eaf`). Microsoft lists .NET 11 as STS and .NET 10 as LTS, both supported until November 2028 at the cutoff; monthly servicing must still be tracked.[^dotnet-support] **Default:** benchmark .NET 10 LTS for client-app stability, then recheck the currently supported servicing release before any decision. Audit licences in the published runtime, not only the source repository.

### 3.3 egui + eframe

- **Rendering performance — Unmeasured.** The inspected 0.38.1 README identifies `egui-wgpu`/`wgpu` as the native backend.[^egui-repo] egui is immediate mode: each rendered frame can lay out and paint the interface again, so repaint frequency and visible-row count matter.[^egui-dpi] Hidden viewports can skip painting, but application logic may still run; minimized/idle behavior must be traced rather than assumed.[^egui-dpi]
- **Memory — Unmeasured.** Measure wgpu resources, font/image caches, the visible widget tree, and accessibility tree. AccessKit's design retains a complete tree in the platform adapter, so accessibility memory is part of the benchmark.[^accesskit]
- **Startup time — Unmeasured.** Measure eframe/winit, wgpu adapter/device creation, font atlas construction, AccessKit initialization, token parsing, and first present. No “Rust is faster” prior is allowed.
- **Native Windows integration — Inference from a custom-rendered toolkit.** Rust can call Windows APIs, but that does not make each egui widget a native window or supply Windows control behavior automatically. Test HWND behavior, IME, focus, keyboard navigation, window snapping, high contrast, and native dialogs.
- **Accessibility and screen readers — Documented foundation, LyfeOS pass unmeasured.** In the 0.38.1 guide, native eframe enables AccessKit by default where an adapter exists; built-in widgets expose roles/names and custom widgets need explicit widget info.[^egui-access] AccessKit's Windows adapter implements UI Automation, but the project says adapters do not cover every element/property and do not yet support rich text or hypertext.[^accesskit] Narrator must validate the actual tree and interactions.
- **DPI scaling — Documented API, backend behavior unmeasured.** egui uses logical points and `pixels_per_point`; `ViewportInfo` exposes the OS native scale and says it should be set when known.[^egui-dpi] Verify that eframe updates it after 125%/150% changes and when crossing monitors, including hit-testing and text rasterization.
- **Developer experience — Documented.** eframe supplies the native application shell and egui uses an immediate-mode Rust model.[^egui-repo] Stable widget IDs, application-owned state, custom virtualization, and accessibility metadata are LyfeOS work. The 0.x release line requires changelog review and exact pins; no formal LTS was found (**Unknown**).
- **Packaging — Mostly unmeasured for the chosen feature set.** Produce a locked x64 MSVC Release build and inventory the executable, DLLs, graphics-driver requirements, fonts, and C/C++ runtime dependencies. Do not assume a single static binary or a particular installer size.
- **Long-term maintenance and licence — Documented.** Release `0.38.1` was published 2026-12-15 at tag commit `4c9460b644b27168d16fdadf646f4390aab2250f`; the default branch was still active at the cutoff.[^egui-repo] The README states MIT OR Apache-2.0 and also identifies separately licensed bundled fonts and code.[^egui-repo] Maintainer concentration, dependency churn, AccessKit compatibility, and upgrade effort need review rather than assuming repository activity guarantees longevity.

### 3.4 Slint

- **Rendering performance — Unmeasured.** Slint offers FemtoVG, Skia, and software rendering, with backend/features configurable at build time and selected at runtime in some configurations.[^slint-repo][^slint-access] Pin and log the exact backend; do not compare one candidate's GPU renderer with another's CPU fallback without labeling it.
- **Memory — Unmeasured.** The upstream README says its runtime lays out elements in a single memory region to reduce allocations; this is an author architectural claim, not independent LyfeOS evidence.[^slint-repo] Measure the actual renderer and accessibility trees.
- **Startup time — Unmeasured.** `.slint` markup is compiled ahead of time, but renderer, runtime, font, token, and accessibility initialization still need measurement.[^slint-repo]
- **Native Windows integration — Inference from a custom-rendered toolkit.** Slint applications can call OS APIs, but native-looking widgets do not prove native Windows control behavior. Test IME, focus, keyboard, high contrast, window behavior, and dialogs.
- **Accessibility and screen readers — Documented foundation, LyfeOS pass unmeasured.** The inspected 1.19.1 Rust manifest enables the `accessibility` feature by default and describes exposing the UI tree to OS accessibility APIs.[^slint-access] Slint's guide requires custom components to declare accessible role, label, and actions.[^slint-access] Validate the resulting Windows UI Automation tree with Narrator.
- **DPI scaling — Documented API, backend behavior unmeasured.** Slint documents logical pixels and a window scale-factor change event for display changes.[^slint-dpi] Verify the pinned winit/Windows backend at 125%/150%, across monitors, and during live setting changes.
- **Developer experience — Documented.** The `.slint` DSL compiles to native code, with live preview, LSP/editor integrations, and a stated stable 1.x API.[^slint-repo] The DSL, property-binding model, custom controls, and licence compliance introduce learning and review costs that are **unmeasured** for LyfeOS.
- **Packaging — Unmeasured for the selected renderer.** Record the compiler/runtime crates, selected backend, DLLs, graphics dependencies, fonts, attribution UI or badge, output bytes, and file count. A software-renderer build is a separate configuration, not a silent fallback.
- **Long-term maintenance and licence — Documented but owner approval required.** Release `v1.19.1` was published 2026-11-24 at commit `5d235f5fbf237c74d18c1c6af4dd1821fe46acd0`; the README states a stable 1.x API.[^slint-repo] The framework is triple-licensed: Royalty-free 2.0, GPLv3, or Commercial. The royalty-free desktop route requires Slint attribution and excludes embedded systems and applications exposing Slint APIs; documentation/examples and third-party assets have their own terms.[^slint-license] This is not legal advice. **Gate:** the owner must select and record the licence route before a benchmark is distributed or Slint enters the shortlist proper.

### 3.5 iced

- **Rendering performance — Unmeasured.** The inspected README lists `iced_wgpu` with Vulkan, Metal, and DX12, plus `iced_tiny_skia` as a software fallback.[^iced-repo] Backend selection and actual RX 9060 XT performance are unknown.
- **Memory — Unmeasured.** Measure renderer caches, widget/state tree, text shaping, and any future accessibility tree. No current LyfeOS number exists.
- **Startup time — Unmeasured.** Measure windowing, renderer/device creation, text/font initialization, token loading, and first present for the exact pinned renderer.
- **Native Windows integration — Unknown beyond basic windowing/rendering claims.** The README claims cross-platform support, but this research did not verify the required Windows control, IME, high-contrast, and shell behaviors for a pinned release.[^iced-repo]
- **Accessibility and screen readers — Blocking evidence gap.** Upstream issue #552, “Implement accessibility support,” was open at the cutoff.[^iced-access] No released upstream end-to-end Windows screen-reader capability was verified. A fork or a future plan is not treated as released upstream support.
- **DPI scaling — Unknown.** Logical units may exist in the API, but adequate primary Windows per-monitor guidance for the pinned version was not found. Require a mixed-DPI prototype before reconsidering.
- **Developer experience — Documented but high risk.** iced describes a type-safe, reactive Elm-inspired model and modular architecture, while explicitly calling itself experimental software.[^iced-repo]
- **Packaging — Unmeasured.** Inventory the selected wgpu or tiny-skia backend, DLLs, shader/font assets, driver requirements, and runtime dependencies for a locked Release build.
- **Long-term maintenance and licence — Mixed signals.** The repository is MIT-licensed and its default branch was active at the cutoff, but release `0.14.0` dates from 2025-12-07 and the README labels the software experimental.[^iced-repo] Activity does not close the accessibility gate.

### 3.6 Win32 + Direct2D/DirectWrite

- **Rendering performance — Unmeasured.** Direct2D is a hardware-accelerated, immediate-mode 2D API built on Direct3D, with a software rasterizer fallback.[^direct2d] The application controls invalidation and presentation, so idle behavior and frame cost depend on the LyfeOS implementation.
- **Memory — Unmeasured.** Measure window/control trees, Direct2D/DirectWrite resources, glyph caches, bitmaps, UI Automation providers, and any C/C++ runtime. The absence of a managed UI runtime does not prove lower total memory.
- **Startup time — Unmeasured.** Measure window/control creation, device/resources, font loading, token parsing, fixture creation, and first present.
- **Native Windows integration — Documented and deepest of the candidates.** Standard HWND controls and Windows APIs are directly available. **Inference:** custom Direct2D content also makes LyfeOS responsible for behavior that a UI framework would otherwise supply.
- **Accessibility and screen readers — Split by control type.** Microsoft supplies UI Automation providers for standard Win32 controls; custom controls require application-provided providers and control patterns.[^uia-providers] Direct2D drawing alone supplies no accessible widget tree.
- **DPI scaling — Documented API plus application responsibilities.** Direct2D expresses coordinates in device-independent pixels and can honor DPI when the manifest is correct.[^direct2d-dpi] The application must still handle per-monitor changes, window dimensions, layout, fonts, and resolution-appropriate assets.
- **Developer experience — High ownership cost (inference).** Direct2D is a graphics API, not a retained control/layout system; Microsoft's own tutorial notes that it does not provide UI components such as lists, boxes, or buttons.[^direct2d-controls] Layout, virtualization, input, focus, theming, testing, and accessibility would be shared LyfeOS code.
- **Packaging — Partly OS-provided, remainder unmeasured.** Direct2D/DirectWrite are Windows APIs; inventory the selected C++ or Rust toolchain runtime, DLLs, fonts, manifests, output bytes, and installer/update needs. The Rust `windows` crate 0.101.0 manifest states MIT OR Apache-2.0, while Microsoft platform/SDK terms still apply.[^windows-rust]
- **Long-term maintenance and licence — OS servicing plus internal burden.** Windows APIs follow Windows servicing; the `windows` crate was active at the cutoff.[^windows-rust] The largest maintenance risk is not the OS API but the custom control and accessibility layer LyfeOS would own. For that reason this option is a reference baseline, not an initial shortlist pick.

## 4. Cross-cutting architecture and PR #18 token contract

PR #18 was open at the cutoff; inspected head: `af1105cef96996c75ed9f2e6cdee05fbd063550f`. Its proposed `crates/design-tokens/` tree is therefore not assumed to exist on `main` yet.[^pr18] Benchmark instructions must be rebased onto the merged token commit before implementation.

The framework choice must not fork or duplicate the design system:

1. **Canonical source:** every candidate reads the same `crates/design-tokens/design-tokens.json`; no candidate copies palette hex values, spacing, typography, radii, motion durations, or contrast pairs into hand-maintained theme files.
2. **Rust candidates:** consume `design_tokens::TokenSet` directly. The inspected API provides `TokenSet::from_str`, `embedded`, alias resolution, typed color lookup, and contrast-pair iteration, so an external benchmark token file does not require a new loading API.[^pr18]
3. **WinUI/WPF candidates:** read the same JSON with a small C# adapter and run cross-language contract vectors produced or checked by the Rust crate. Tests must cover alias resolution, every declared contrast pair, theme names/roles, spacing/radii/type/motion values, malformed aliases, and reduced-motion rules. This keeps the Rust crate as the canonical validator without adding a runtime FFI dependency to every C# app.
4. **No silent semantic drift:** adapter tests compare resolved values and WCAG ratios, not just JSON parsing. A framework's theme engine maps resolved tokens; it does not become a second source of truth.
5. **Optional FFI is not the default:** if the owner later requires C# to call the Rust implementation at runtime, specify a versioned C ABI, packaging, panic/error behavior, and ABI tests as a separate change. It is not needed for the first token-parity benchmark.
6. **Shared Rust core is a separate benchmark:** Rust UIs can call Rust core code in process, while C# UIs may need IPC/FFI. Do not let that implementation convenience decide the UI framework without measuring and reviewing the actual versioned application boundary. The first UI benchmark uses the same deterministic local fixture in every candidate and does not claim to measure core IPC.

All candidates must implement the same behavior: light/dark/high-contrast themes, live theme change, keyboard focus, accessible names/roles/states, logical rather than physical-pixel layout, static solid surfaces, no rendering while hidden, and reduced motion. Windows documents `UISettings.AnimationsEnabled` for WinUI apps; other frameworks need an equivalent OS-setting query/listener or an explicitly documented app-level gate, and none receives an automatic pass without a frame trace.[^reduced-motion]

## 5. Adoption gates before any final pick

A later decision record must include:

- Exact framework/runtime commits or tags, feature flags, renderer, lockfiles, dependency tree/SBOM, licences, notices, and redistribution obligations.
- Security and supply-chain review, updater/telemetry behavior, signing story, Defender behavior on the unmodified published output, and a reversible install/rollback plan.
- Raw target-PC results with variance, not only averages; Narrator and keyboard results; 125%/150% and mixed-DPI evidence; reduced-motion and hidden-rendering traces.
- A real shared-core boundary prototype and an estimate of custom-control/accessibility maintenance.
- Explicit rejection reasons for every eliminated option and an owner-approved performance budget. No numeric CPU/RAM budget is invented before the baseline exists.

## 6. Small benchmark plan for the owner's Windows PC

### 6.1 Target and fairness controls

**Target hardware:** Ryzen 5 9600X, RX 9060 XT 16 GB, 16 GB DDR5, matching `ROADMAP.md`. Use a physical Windows 11 x64 installation, plugged in, with no overclock/undervolt, no RAM cleaner, no game overlay, and no Defender exclusion. Record Windows build, AMD chipset/GPU driver versions, active power scheme, and the GPU actually selected. Use the RX 9060 XT through Windows' per-app High performance graphics preference where available; record that setting and verify it in Task Manager.

Close unrelated applications and use the same user session, display topology, wallpaper, and background load for every candidate. The owner may change DPI and animation settings for the tests; the agent must not change the owner's display or inject input. Owner-approved prerequisites are Visual Studio with the .NET desktop and C++ workloads, a Windows 11 SDK, the .NET 10 SDK, and Rust stable with the MSVC target; record their versions. The agent will not install a VM or download large tools. The owner may install prerequisites separately, but nobody should weaken security for this benchmark.

**Default build configuration:**

- x64 Release, unpackaged, self-contained, non-single-file folders; no installer during timing.
- C# candidates use .NET 10 LTS and equivalent target framework/runtime settings. WinUI uses Windows App SDK `2.7.2` with `WindowsPackageType=None` and `WindowsAppSDKSelfContained=true`; WPF uses the inspected .NET 10 servicing line. Record the exact TFM, confirm it is supported by the pinned WinUI package, and recheck supported patches immediately before running.[^winui-deploy][^dotnet-support]
- Rust candidates use stable MSVC, `Cargo.lock`, `--locked --release`, default opt-level, and no LTO unless every candidate has an equivalent explicitly approved configuration.
- Disable .NET Native AOT, trimming, and ReadyToRun for the first pass. Do not compare a development Debug build with Release builds.
- Use the same token JSON commit, fixture, fonts, icon assets, window logical size, and workload. Record any framework-required difference instead of hiding it.
- Run an accessibility smoke test before timing. A candidate that cannot expose basic roles/names is reported as a failure, not tuned until the problem disappears from the dataset.

### 6.2 Common workload

The minimal app has one 1100×720 logical-pixel window containing:

- A title/header, light/dark/high-contrast selector, reduced-motion indicator, and two buttons (`Reload`, `About`).
- A labelled search field, a navigation list, a results list, and a details pane.
- A deterministic fixture of 20,000 rows with stable IDs, mixed-length UTF-8 text, and one shared original icon at two resolutions. Generate rows locally; do not time disk or network access.
- Empty/idle mode with zero rows and loaded mode with all 20,000 rows. Only visible rows may be realized, but every candidate must disclose its virtualization method; paging the model to hide a non-virtualized control is a failure.
- No blur, transparency stack, live shader, startup delay, decorative animation, telemetry, or persistent service. Static artwork is optional and excluded from the first timing pass.

The app exposes `--self-test`, `--rows 20000`, `--tokens <path>`, `--fixture <path>`, `--out <directory>`, and `--scenario <idle|loaded|scroll|reduced-motion>`. Self-test fails on token/contrast mismatches, wrong row count, duplicate stable IDs, missing accessible names on the common controls, or missing result-schema fields.

### 6.3 Trial matrix

Run the full matrix for WinUI 3, WPF, and egui. Run Slint only after its licence gate; Win32/Direct2D is optional. Keep iced out unless new released accessibility evidence appears.

| Test | Minimal protocol | Required raw output |
|---|---|---|
| Cold startup | Three trials per candidate, each after a full reboot and login; launch the same published folder once. Do not claim a reboot-free launch is cold. | External process-creation timestamp, app first-frame mark, interactive mark, Windows build, trial log. |
| Warm startup | Ten trials per candidate after a 10-second closed-process interval; randomize candidate order and include a 2-minute pause after every five trials. | Same marks plus outliers and failed launches; never delete outliers without a recorded reason. |
| Idle and loaded memory | In three warm runs, sample after 10 seconds idle with zero rows, then after loading 20,000 rows, scrolling to row 10,000, and settling for 10 seconds. Repeat after minimizing for 10 seconds. | Working set (`WorkingSet64`), private bytes (`PrivateMemorySize64`, not labelled as commit), peak working set, process CPU, and GPU dedicated/shared memory where Windows exposes it. Include raw samples, not only Task Manager screenshots. |
| Rendering and suspend | Three 10-second self-driven scroll traces at a fixed 60 updates/second, then 10 seconds visible-idle and 10 seconds minimized with the caret disabled. Use PresentMon if already installed and compatible; otherwise label app frame timestamps as lower-confidence. | Presented frames, app frame durations, frame-rate/frame-time p95 and 1% low where supported, CPU/GPU utilization where available, dropped/failed captures, and frames while idle/hidden. |
| DPI | Test 100%, 125%, and 150%. At each scale, check text, icons, row bounds, focus ring, hit-testing, and clipping. Move the running window between 100% and 150% monitors without restarting. | Scale/monitor topology, logical and physical bounds, PerMonitorV2/manifest state, screenshots at each scale, and a pass/fail checklist. |
| Screen reader | Full Windows Narrator pass at 150%, plus a smoke pass at 125%. Record Narrator/OS versions. NVDA is optional only if already installed; do not download it for this small pass. | Completed checklist, UIA tree/inspector output if available, exact speech/transcript for every failure, and steps to reproduce. |
| Reduced motion | Repeat with Windows animation effects on and off. Verify token reduced-motion values, no decorative/startup animation, essential state changes that follow the token rule (instant or opacity-only), and no continuous idle frames. | Setting state, app gate state, 10-second frame trace, and checklist. A screenshot alone is insufficient. |
| Packaging | Publish each candidate using the default configuration and inventory the result. Optionally time a single-file build separately; never mix its first-extraction cost into folder-based results. | Publish command, file count, total bytes, largest files, runtime prerequisites, notices/SBOM, and first-launch notes. |

For startup, report median, range, and p95 for warm trials; with only three cold and ten warm trials, label percentiles as descriptive and show every point. For memory and frames, report median and range plus raw CSV. Expand the trial count if distributions overlap. Do not declare a winner when distributions overlap or when hardware/software configurations differ. Set performance budgets only after reviewing this baseline.

### 6.4 Accessibility and reduced-motion checklist

Every candidate must complete the same script:

1. Tab and Shift+Tab through every control in a logical order; focus is always visible and never trapped.
2. Narrator announces the window title, navigation, search label, both buttons, theme selector, results list, row name/role/state, selected row, row count/position where supported, and details pane.
3. Invoke `Reload` and `About` from keyboard and Narrator; read the updated status without a mouse.
4. Enter and edit UTF-8 search text, move by character/word/line, select text, and verify IME candidate window behavior where an IME is available.
5. Change theme and row selection; names, roles, states, values, focus, and events remain correct. No meaningful state is conveyed by color alone.
6. Open any popup/tooltip, dismiss with Escape, and verify focus returns to the invoking control.
7. With animation effects off, all decorative motion stops and essential changes remain perceivable. With the window minimized/occluded, rendering suspends and no persistent worker spins.

Microsoft recommends testing critical workflows with Narrator and Accessibility Insights rather than relying only on automated checks.[^ms-access-test] Any missing name/role, keyboard trap, unrecoverable focus loss, or unannounced primary workflow is a release-blocking result for that candidate.

## 7. Minimal benchmark app skeleton specification

This is an implementation-ready spec, **not an implemented benchmark**. No app code was built or run for this docs-only change.

### 7.1 Proposed future layout

```text
benchmarks/ui/
  README.md
  shared/
    fixture.json
    result.schema.json
    accessibility-checklist.md
  harness/
    run-benchmarks.ps1
    collect-system.ps1
  winui3/
  wpf/
  egui/
  slint/
  win32-direct2d/
  results/
    template.md
```

`iced/` is added only if its deferral gate changes. `results/` contains generated local output and is not committed. Each candidate directory contains its minimal source, manifest/project files, dependency lockfile, licence notices, and a short `README.md` recording exact build/publish commands and unavoidable deviations.

### 7.2 Common implementation contract

- Use one shared fixture and one read-only copy of the PR #18 token JSON. Record its SHA-256 in every result.
- Expose stable automation IDs for the common controls and export marks as JSON Lines: `process_started`, `tokens_loaded`, `fixture_loaded`, `first_frame_app_mark`, `interactive`, `scenario_started`, and `scenario_finished`.
- `first_frame_app_mark` is not represented as an independent presentation timestamp. If PresentMon/ETW capture is unavailable, report that limitation.
- Use `QueryPerformanceCounter` for durations and UTC only for wall-clock correlation. The external harness records process creation; the app records its own marks.
- Sample memory from the external harness so the app does not perturb itself. Use the same PowerShell/process counters for every candidate.
- Keep benchmark code out of production startup paths. No artificial sleep, prewarming, hidden browser, persistent service, or background result upload is allowed.
- Log framework version/commit, renderer/backend, DPI awareness, scale factor, repaint mode, virtualization mode, accessibility adapter, animation setting, and token/fixture hashes.

### 7.3 Candidate-specific minimums

| Candidate | Minimal implementation and required logging |
|---|---|
| WinUI 3 | C# unpackaged app; Windows App SDK 2.7.2; standard virtualized list where practical; custom automation peers for custom tokens/controls; log `UISettings.AnimationsEnabled`, XAML framework/runtime versions, and deployment mode. |
| WPF | Modern .NET 10 app; PerMonitorV2 manifest; standard virtualized list where practical; automation peers for custom controls; log `RenderCapability.Tier`, runtime version, DPI transforms, and deployment mode. |
| egui | eframe/egui 0.38.1 with wgpu and AccessKit explicitly verified; realize only visible rows; log `native_pixels_per_point`, `pixels_per_point`, repaint mode, AccessKit version, and visible/realized row counts. |
| Slint | Slint 1.19.1 with accessibility enabled and licence route recorded; realize only visible rows; log `SLINT_BACKEND`, selected renderer, scale factor, and accessibility feature set. Do not distribute before attribution/licence review. |
| Win32 + Direct2D | Prefer standard Win32 controls for the control baseline; any Direct2D-drawn interactive control must implement UIA directly or through a recorded AccessKit integration. Log DPI awareness, render-target type, device removed/occluded state, and provider implementation. |

### 7.4 Build and run command shape

These commands are the owner-facing specification; they were **not executed** in the Linux research sandbox. Adjust only for a documented, applied framework requirement and paste the exact final command back with results. After PR #18 is available, run the C# publish commands from the future `benchmarks/ui` directory:

```powershell
dotnet publish .\wpf\BenchUi.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=false -p:PublishAot=false -p:PublishReadyToRun=false -o .\out\wpf
dotnet publish .\winui3\BenchUi.csproj -c Release -r win-x64 --self-contained true -p:PublishSingleFile=false -p:PublishAot=false -p:PublishReadyToRun=false -o .\out\winui3
```

Run this command from each Rust candidate directory with its committed `Cargo.lock`:

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc
```

Copy the executable and every required runtime/asset file into `benchmarks/ui/out/<candidate>`. Then run the harness from `benchmarks/ui`:

```powershell
.\harness\run-benchmarks.ps1 -Candidate wpf -PublishDir .\out\wpf -Tokens ..\..\crates\design-tokens\design-tokens.json -Fixture .\shared\fixture.json -Out .\results\wpf
.\harness\run-benchmarks.ps1 -Candidate winui3 -PublishDir .\out\winui3 -Tokens ..\..\crates\design-tokens\design-tokens.json -Fixture .\shared\fixture.json -Out .\results\winui3
.\harness\run-benchmarks.ps1 -Candidate egui -PublishDir .\out\egui -Tokens ..\..\crates\design-tokens\design-tokens.json -Fixture .\shared\fixture.json -Out .\results\egui
```

The harness must refuse to compare directories with missing token/fixture hashes or mismatched scenario definitions.

### 7.5 Result schema

Each trial produces one JSON record and append-only CSV samples. Required fields are:

| Group | Fields |
|---|---|
| Identity | `schema_version`, `candidate`, `framework_version`, `framework_commit`, `app_commit`, `publish_command`, `renderer`, `accessibility_adapter` |
| Machine | `os_build`, `cpu`, `gpu`, `gpu_driver`, `power_scheme`, `selected_gpu`, `memory_gib`, `monitor_topology` |
| Reproducibility | `token_sha256`, `fixture_sha256`, `runtime_mode`, `single_file`, `lto`, `dotnet_aot`, `ready_to_run`, `power_or_driver_changes` |
| Scenario | `scenario`, `trial`, `dpi_percent`, `reduced_motion`, `rows`, `realized_rows`, `started_utc`, `duration_ms` |
| Startup | `process_start_qpc`, `first_frame_app_qpc`, `interactive_qpc`, `startup_to_first_frame_ms`, `startup_to_interactive_ms`, `capture_quality` |
| Memory | `idle_working_set_bytes`, `idle_private_bytes`, `loaded_working_set_bytes`, `loaded_private_bytes`, `peak_working_set_bytes`, `minimized_working_set_bytes`, `gpu_memory_bytes_or_null` |
| Rendering | `requested_frames`, `presented_frames`, `frame_time_csv`, `cpu_percent_or_null`, `gpu_percent_or_null`, `idle_frames`, `minimized_frames`, `capture_quality` |
| Manual gates | `dpi_pass`, `narrator_pass`, `keyboard_pass`, `reduced_motion_pass`, `hidden_suspend_pass`, `failures`, `screenshots`, `transcript` |
| Package | `publish_file_count`, `publish_total_bytes`, `runtime_prerequisites`, `notices_sbom_path` |

Use `null` with a reason in `failures` when a metric cannot be captured. Never substitute zero for missing data.

## 8. What to paste back

Paste text and CSV/JSON, not executables. Redact usernames, local paths, and other personal data. Include failed runs and tool limitations.

1. **Machine context** from these commands:

   ```powershell
   [Environment]::OSVersion.Version
   Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' | Select-Object CurrentBuild, UBR
   Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name
   Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion, CurrentHorizontalResolution, CurrentVerticalResolution
   powercfg /getactivescheme
   ```

2. **One summary table** with candidate/version/renderer, cold median and full range, warm median/p95/range, idle and loaded working set plus private bytes, minimized memory, idle/minimized frame counts, publish bytes/file count, DPI result, Narrator result, and reduced-motion result.
3. **Raw startup CSV/JSON and memory samples**, including every trial and any excluded trial with its reason.
4. **Rendering captures** or, if unavailable, the app frame timestamps and an explicit `capture_quality=app_only` limitation.
5. **DPI evidence:** 125% and 150% screenshots, mixed-monitor result, physical/logical bounds, and any clipping or blurry assets.
6. **Accessibility evidence:** the completed checklist and exact Narrator transcript for failures. “Narrator works” without the checklist is not enough.
7. **Reduced-motion/hidden evidence:** setting state and the 10-second frame traces, not just screenshots.
8. **Packaging evidence:** exact publish commands, output inventory, prerequisites, and licence/notice/SBOM paths.

Copy/paste summary template:

```text
Candidate:
Framework commit/tag and renderer:
App commit and token/fixture SHA-256:
Windows build / GPU driver / power scheme / selected GPU:
Cold startup ms (all 3 trials; median):
Warm startup ms (all 10 trials; median / p95 / range):
Idle working set + private bytes:
Loaded working set + private bytes (20,000 rows):
Minimized memory and idle/minimized frames:
Scroll frame capture quality and results:
100% / 125% / 150% / mixed-DPI results:
Narrator version, checklist, and failures:
Reduced-motion and hidden-suspend results:
Publish command, bytes, file count, and prerequisites:
Raw CSV/JSON and screenshot/transcript references:
Unexpected deviations or missing metrics:
```

## 9. Decision after research

No final pick is made here. After the owner returns comparable measurements and accessibility evidence, a follow-up should record the selected option, measured budgets, rejected alternatives, token/adapter conformance, shared-core boundary, licence/SBOM review, packaging/rollback plan, and remaining limitations. Until then, the design-tokens package remains framework-neutral and all performance cells remain **unmeasured**.

## Sources

[^pr18]: [LyfeOS PR #18: framework-neutral design tokens package](https://github.com/heylyfe/LyfeOS/pull/18), inspected head `af1105cef96996c75ed9f2e6cdee05fbd063550f`; [public token API at that head](https://github.com/heylyfe/LyfeOS/blob/af1105cef96996c75ed9f2e6cdee05fbd063550f/crates/design-tokens/src/tokens.rs). Accessed 2026-12-20.
[^winui-overview]: Microsoft Learn, [WinUI 3](https://learn.microsoft.com/en-us/windows/apps/winui/winui3/) and [Windows App SDK](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/). Accessed 2026-12-20.
[^winui-access]: Microsoft Learn, [Accessibility overview](https://learn.microsoft.com/en-us/windows/apps/design/accessibility/accessibility-overview), including XAML controls, custom automation peers, DirectX interop, and manual verification. Accessed 2026-12-20.
[^winui-dpi]: Microsoft Learn, [Windows app development best practices](https://learn.microsoft.com/en-us/windows/apps/get-started/best-practices), DPI awareness and accessibility testing sections. Accessed 2026-12-20.
[^winui-deploy]: Microsoft Learn, [Windows App SDK deployment overview](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/deploy-overview), [self-contained deployment](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/self-contained-deploy/deploy-self-contained-apps), and [unpackaged WinUI distribution](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/unpackage-winui-app). Accessed 2026-12-20. The single-file pages contain configuration-specific guidance; this benchmark deliberately uses non-single-file folders.
[^winui-servicing]: Microsoft Learn, [Windows App SDK release channels and servicing policy](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/release-channels). Accessed 2026-12-20.
[^winui-license]: [Windows App SDK `v2.7.2` LICENSE](https://github.com/microsoft/WindowsAppSDK/blob/85b42a60c2753e832d032b926752346c45736c93/LICENSE) and [`v2.7.2` release](https://github.com/microsoft/WindowsAppSDK/releases/tag/v2.7.2). Accessed 2026-12-20.
[^wpf-access]: Microsoft Learn, [WPF accessibility best practices](https://learn.microsoft.com/en-us/dotnet/framework/ui-automation/accessibility-best-practices). The page concerns the underlying WPF automation model; current-version behavior still requires testing. Accessed 2026-12-20.
[^wpf-dpi]: Microsoft Learn, [Windows app development best practices](https://learn.microsoft.com/en-us/windows/apps/get-started/best-practices) and [Developing a Per-Monitor DPI-Aware WPF Application](https://learn.microsoft.com/en-us/windows/win32/hidpi/declaring-managed-apps-dpi-aware). Accessed 2026-12-20.
[^wpf-render]: Microsoft Learn, [WPF graphics rendering tiers](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/advanced/graphics-rendering-tiers). Accessed 2026-12-20.
[^wpf-interop]: Microsoft Learn, [WPF and Win32 interop](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/advanced/wpf-and-win32-interoperation). Accessed 2026-12-20.
[^dotnet-deploy]: Microsoft Learn, [.NET application publishing overview](https://learn.microsoft.com/en-us/dotnet/core/deploying/). Accessed 2026-12-20.
[^dotnet-support]: Microsoft Learn, [.NET releases, patches, and support](https://learn.microsoft.com/en-us/dotnet/core/releases-and-support). Accessed 2026-12-20.
[^wpf-license]: [WPF `v11.0.1` LICENSE.TXT](https://github.com/dotnet/wpf/blob/e393edb7acbe5f12e537a2f59844b466c78c6304/LICENSE.TXT), [`v11.0.1` tag](https://github.com/dotnet/wpf/tree/e393edb7acbe5f12e537a2f59844b466c78c6304), and [`v10.0.16` release](https://github.com/dotnet/wpf/releases/tag/v10.0.16). Accessed 2026-12-20.
[^egui-repo]: [egui `0.38.1` README](https://github.com/emilk/egui/blob/4c9460b644b27168d16fdadf646f4390aab2250f/README.md) and [`0.38.1` release](https://github.com/emilk/egui/releases/tag/0.38.1). Accessed 2026-12-20.
[^egui-access]: [egui `0.38.1` accessibility guide](https://github.com/emilk/egui/blob/4c9460b644b27168d16fdadf646f4390aab2250f/docs/accessibility.md). Accessed 2026-12-20.
[^egui-dpi]: egui 0.38.1 API documentation, [crate overview and immediate mode](https://docs.rs/egui/0.38.1/egui/) and [`ViewportInfo`](https://docs.rs/egui/0.38.1/egui/struct.ViewportInfo.html). Accessed 2026-12-20.
[^accesskit]: [AccessKit README at inspected head `0e67cb55053f23bbb561715461c8a3b5dda86f83`](https://github.com/AccessKit/accesskit/blob/0e67cb55053f23bbb561715461c8a3b5dda86f83/README.md); Windows adapter release `accesskit_windows-v0.35.3` at `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8`. Accessed 2026-12-20.
[^slint-repo]: [Slint `v1.19.1` README](https://github.com/slint-ui/slint/blob/5d235f5fbf237c74d18c1c6af4dd1821fe46acd0/README.md) and [`v1.19.1` release](https://github.com/slint-ui/slint/releases/tag/v1.19.1). Accessed 2026-12-20.
[^slint-access]: [Slint `v1.19.1` Rust manifest](https://github.com/slint-ui/slint/blob/5d235f5fbf237c74d18c1c6af4dd1821fe46acd0/api/rs/slint/Cargo.toml), [current cargo-feature reference](https://docs.slint.dev/latest/docs/rust/slint/docs/cargo_features/), and [accessibility best practices](https://docs.slint.dev/latest/docs/slint/guide/development/best-practices/). “Latest” documentation can describe unreleased work; the pinned manifest is the version evidence. Accessed 2026-12-20.
[^slint-dpi]: Slint documentation, [positioning and logical pixels](https://docs.slint.dev/latest/docs/slint/guide/language/coding/positioning-and-layouts/) and [`Window` scale-factor events](https://docs.slint.dev/latest/docs/cpp/api/slint/window/). Accessed 2026-12-20; pinned-backend behavior remains unmeasured.
[^slint-license]: [Slint `v1.19.1` LICENSE.md](https://github.com/slint-ui/slint/blob/5d235f5fbf237c74d18c1c6af4dd1821fe46acd0/LICENSE.md) and [Royalty-free License 2.0 at that tag](https://github.com/slint-ui/slint/blob/5d235f5fbf237c74d18c1c6af4dd1821fe46acd0/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md). Accessed 2026-12-20.
[^iced-repo]: [iced `0.14.0` README](https://github.com/iced-rs/iced/blob/3997291f318a8bc06fa522f5579836fb3feb94df/README.md) and [`0.14.0` release](https://github.com/iced-rs/iced/releases/tag/0.14.0). Accessed 2026-12-20.
[^iced-access]: [iced issue #552: Implement accessibility support](https://github.com/iced-rs/iced/issues/552), open when checked 2026-12-20.
[^direct2d]: Microsoft Learn, [About Direct2D](https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-overview). Accessed 2026-12-20. Performance statements there are API/vendor claims, not LyfeOS measurements.
[^direct2d-dpi]: Microsoft Learn, [Direct2D and High-DPI](https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-and-high-dpi). Accessed 2026-12-20.
[^direct2d-controls]: Microsoft Learn, [DirectX game tutorial: adding a user interface](https://learn.microsoft.com/en-us/windows/uwp/gaming/tutorial--adding-a-user-interface), which notes that Direct2D does not provide UI components. Accessed 2026-12-20.
[^uia-providers]: Microsoft Learn, [UI Automation Providers Overview](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-providersoverview). Accessed 2026-12-20.
[^windows-rust]: [`windows` crate 0.101.0 manifest at inspected windows-rs head `1db473b25b925546ebda3d7e530f4db5fe6dc2ee`](https://github.com/microsoft/windows-rs/blob/1db473b25b925546ebda3d7e530f4db5fe6dc2ee/crates/libs/windows/Cargo.toml) and the repository's MIT/Apache licence files. Accessed 2026-12-20.
[^reduced-motion]: Microsoft Learn, [Composition tailoring for WinUI apps](https://learn.microsoft.com/en-us/windows/apps/develop/composition/composition-tailoring), `UISettings.AnimationsEnabled` guidance. Accessed 2026-12-20.
[^ms-access-test]: Microsoft Learn, [Windows app development best practices](https://learn.microsoft.com/en-us/windows/apps/get-started/best-practices), accessibility testing guidance. Accessed 2026-12-20.
