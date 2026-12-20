# Third-party audit

## Application

Terminal core and its Win32 adapter are original project source. They contain no third-party source libraries and redistribute no Windows Terminal, WSL, conhost, compiler, CMake, or other binaries. Windows Terminal, WSL, and conhost are external Windows components invoked through documented interfaces; no upstream source is forked or copied.

The packaged-application SBOM therefore has no third-party components. CMake, GCC, and MSVC are build prerequisites supplied by the development environment, not application dependencies.

## CI-only action

- Component: `actions/checkout`
- Exact source: https://github.com/actions/checkout/tree/11bd71901bbe5b1630ceea73d27597364c9af683
- Release: v4.2.2, resolved to the full commit above
- License: MIT, https://github.com/actions/checkout/blob/11bd71901bbe5b1630ceea73d27597364c9af683/LICENSE
- Use: GitHub-hosted CI checkout only; not linked, packaged, or redistributed with Terminal
- Security: workflow references the full commit rather than a mutable branch or version tag
- Maintenance: GitHub Actions maintained upstream; update deliberately after reviewing release notes and the license

The action's own source and notices remain in its upstream repository and runner download. No action source is copied into this repository, so this application does not redistribute its license text.
