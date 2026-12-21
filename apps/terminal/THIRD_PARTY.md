# Third-party audit

## Application

Terminal core, its Win32 adapters, and the agent provider probe are original project source. They contain no third-party source libraries and redistribute no Windows Terminal, WSL, conhost, agent provider, compiler, CMake, or other binaries. Windows components and agent providers are external software invoked through documented interfaces; no upstream source is forked or copied. The runner, scrollback actions, and probe add no dependencies.

## Optional external hosts (launched, never bundled)

Terminal can start these if the owner installs them. No source, binary, or notice is copied, linked, or redistributed, so they add nothing to the SBOM and create no licence obligation for Terminal. Researched 2026-12-20 through the GitHub API; not installed or run by the agent.

| Host | Upstream | Version observed | Licence | Why |
| --- | --- | --- | --- | --- |
| WezTerm | https://github.com/wezterm/wezterm | tag 20240203-110809-5046fc22 (nightlies since) | MIT; bundled fonts OFL-1.1 | Splits, multiplexer, SSH, scripting; argv launch via `start --`. |
| Alacritty | https://github.com/alacritty/alacritty | v0.17.0 | Apache-2.0 | Light host; argv launch via `-e`. Its Windows `tty/windows/mod.rs` was read to derive the no-quoting launcher-path rule; no code copied. |

## Ideas, not code

Layouts, history search and prediction, the risky-command check, the agent pane, the error explainer and the startup line are original code. The ideas come from features seen in Windows Terminal (split panes), Warp (AGPL-3.0; command blocks and AI explanations), Wave Terminal (Apache-2.0), Microsoft Intelligent Terminal (MIT; agent pane with local models) and wmux (MIT; notifications). No source from any of them was read for implementation or copied; GPL/AGPL code stays out entirely.

The packaged-application SBOM therefore has no third-party components. CMake, GCC, and MSVC are build prerequisites supplied by the development environment, not application dependencies.

## CI-only action

- Component: `actions/checkout`
- Exact source: https://github.com/actions/checkout/tree/3d3c42e5aac5ba805825da76410c181273ba90b1
- Release: v7.0.1, resolved to the full commit above
- License: MIT, https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/LICENSE
- Use: GitHub-hosted CI checkout only; not linked, packaged, or redistributed with Terminal
- Security: workflow references the full commit rather than a mutable branch or version tag
- Maintenance: GitHub Actions maintained upstream; update deliberately after reviewing release notes and the license

The action's own source and notices remain in its upstream repository and runner download. No action source is copied into this repository, so this application does not redistribute its license text.
