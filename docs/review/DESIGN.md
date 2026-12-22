# Review

An app of its own, not a tab in Workspaces: it is useful without agents, and Workspaces stays able to run without Git. The idea is from Tern (https://github.com/stencil-hq/tern commit `5469cf783ef37901c43b1e089309afcd369fa484`, MIT). Nothing was copied, so no notice is owed.

## What it does
- The base is the last commit, or the place where the branch left its trunk. Of more trunks, the one it left last counts.
- A tick belongs to the file as it was when you saw it. When the file changes, the tick is gone.
- A comment keeps the text of its line, so it moves along when lines are added above it.
- The list is read again each time the window comes to the front.
- Ticks, comments and the folders of before are in `%LOCALAPPDATA%\LyfeOS\Review`. Nothing is written in the folder itself.

## Safety
A folder from someone else can name programs that Git runs by itself. Each call therefore:
- starts `git.exe` only from a full path in `PATH`, never from the folder;
- removes every `GIT_*` variable;
- switches off filters, text converters, diff tools, file watchers, hooks and the fetching of missing files;
- tells Git not to write, not even to refresh its index.

Links are named but not followed. Hidden characters and ones that turn text around are shown as marks. A file's changes stop at 4 MB or 20,000 rows, and the window says so.

`tests/review.rs` has four tests that plant such programs. They count as proof only where plain Git does run the planted program, which is checked when `CI` is set. On a PC where Git itself refuses, they print `NOT PROVEN`.

## Limits
- Each line is coloured by itself, so a comment over many lines looks like code.
- No staging, committing or undoing of changes, and no side by side view.
- One comment is one line of text.
