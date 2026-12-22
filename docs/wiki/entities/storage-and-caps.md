# Storage and development caps

Status: rules from owner documents. Not yet enforced by any tooling.

- [verified] AGENTS.md: the storage root is `D:\LyfeOS`. Check free space and filesystem first. Never format drives or delete unrelated files.
- [verified] AGENTS.md: shared caches, no duplicate models, no ISO or VM for now, and no binaries, secrets, models or Windows media in Git.
- [verified] ROADMAP.md: incremental storage caps are D: 2 GB and C: 250 MB per task. Argus is allowed D: 15 GB and C: 5 GB. Stop before exceeding a cap.
- [verified] ROADMAP.md is the only owner document that states these caps. No other document conflicts with them.
- [verified] The owner's D: drive is exFAT, and Cargo cannot unpack its registry there (os error 87), so the Cargo registry has to stay on C:. Recorded in `docs/monitor/FORK_CANDIDATE.md` on `feature/monitor-argus-launcher`.
- [verified] ROADMAP.md: no elevation, installed-app or OS changes, or destructive actions without approval.
