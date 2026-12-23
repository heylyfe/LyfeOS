# Architecture
In use: apps/, crates/ (shared code), services/, tests/, benchmarks/, docs/, scripts/, third_party/. Compare native C#/WinUI/WPF/Rust prototypes before stack choice. Independently installable apps, versioned interfaces, on-demand services. AI isolation requires separate sessions or VM fallback, independent input, verified GPU assignment, CPU/RAM budgets, consent and emergency stop. No changes to Windows itself. The apps are connected by [Session](session/DESIGN.md), a normal user process.

Sandbox (P3) design: [docs/sandbox/ARCHITECTURE.md](sandbox/ARCHITECTURE.md).

## JARVIS Core prototype

The owner-authorised isolated prototype lives in `apps/jarvis` and implements deterministic input routing, optional structured model interpretation, independent policy/confirmation, typed execution, verification, bounded context/audit, resource-aware model residency, a text CLI and voice provider traits. Search, Monitor, Explorer and Storage remain behind adapters so that the prototype does not depend on them directly. Real inference, native Windows behavior and owner-hardware performance are not verified.

See [JARVIS prototype architecture](jarvis/ARCHITECTURE.md), [voice contract](jarvis/VOICE-CONTRACT.md) and [verification evidence](jarvis/VERIFICATION.md).
