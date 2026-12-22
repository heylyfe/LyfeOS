# Review: test on a real PC

Nothing here was run on Windows yet. Needs Git for Windows.

1. Run `cargo test` in `apps/review` with `CI=1` set (`$env:CI=1; cargo test`). All tests pass and none prints `NOT PROVEN`.
2. Install Review with Setup. Open it, press **Choose folder** and pick a Git folder with changes. No administrator prompt.
3. New, changed, moved and deleted files are in the list, with the right numbers. Compare with `git status`.
4. Press **Whole branch** on a branch with commits. The line under the title names the right branch.
5. Tick a file off, change it in another app and come back: the tick is gone.
6. Choose a line, type a comment, press Enter. Add a line above it in the file: the comment stays with its line. **Copy 1 comment** and paste it in a chat.
7. **Clear** asks first. Close and open Review: ticks and comments are still there.
8. Open a big folder and a file with very long lines. Scroll to the side. Note anything slow or smeared.
9. Repeat with the keyboard only, Narrator, the dark theme, high contrast, and 100% and 200% scaling.
10. `git status` before and after is the same.
