# Clipboard config

Lightweight configuration types extracted from `clipboard-history` at commit `17ce9ff657dd12b5ec37dbdd26d0c16d4cdb3baa` (draft PR #22). `HistoryConfig` preserves that crate’s fields, defaults, validation, excluded-application defaults, and name normalization. `ClipboardConfig` adds the prototype’s fixed Ctrl+Alt+V hotkey as a normalized, configurable value.

This crate intentionally excludes the Clipboard UI, clipboard capture, cryptography, and history storage. PR #22 remains unchanged; integration should make `clipboard-history` consume this crate rather than maintain a second policy definition.
