# Review

Shows what an agent changed in a Git folder, so you can check it before you commit.

- **Not committed** or **Whole branch**, one file at a time, with code colours.
- Tick files off. A tick goes away when the file changes again.
- Choose a line and add a comment. **Copy comments** makes one text to paste to your agent.
- It only reads. It never commits, never sends anything, and never runs a program that the folder names.

Start: `review.exe [folder]`, **Review changes** on a chat in Workspaces, Launcher, or "open review" to JARVIS. It needs [Git for Windows](https://gitforwindows.org), which is not included.

Keys: Up and Down for files and lines, Space ticks a file, Enter goes from the file to its lines, to the comment and back, Esc goes back.

Design: [docs/review/DESIGN.md](../../docs/review/DESIGN.md). Test on a real PC: [docs/review/OWNER-TEST.md](../../docs/review/OWNER-TEST.md). Dependencies: [SBOM.md](SBOM.md).
