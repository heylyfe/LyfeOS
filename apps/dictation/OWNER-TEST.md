# UNRUN Windows and real-microphone acceptance test

**No step below ran in the agent sandbox.** Do not run these steps on an active desktop until the owner chooses an isolated test session. The implementation must not be described as Windows-, microphone-, accessibility-, gaming-, or performance-verified until the owner supplies results.

## Preparation

1. Build the separate TinyASR worker and Dictation with the README commands. Use only owner-approved pinned models and review their licences.
2. Close other LyfeOS apps that use the chosen hotkey. Start Dictation with `--enabled` and `--language en`.
3. Open Notepad with an empty non-password document. Keep the Dictation console visible so errors can be recorded without saving dictated text.

## Checks

| Check | Action | Expected result | Actual result / evidence |
|---|---|---|---|
| Idle privacy | Wait 30 seconds without pressing the hotkey. | Microphone indicator/LED stays off; no Dictation worker process exists. | UNRUN |
| English hold/release | Hold Ctrl+Alt+D, say a short sentence, release. | `MIC ON` appears only while capture is active; text appears at the caret; no Enter is sent. | UNRUN |
| Escape during capture | Hold the hotkey, press Esc before release. | Capture stops and no text appears. | UNRUN |
| Escape during recognition | Release, then press Esc while `transcribing` is shown. | Worker exits and no text appears. | UNRUN |
| French | Restart with `--language fr`; dictate a sentence with accents. | The same French text appears; it is not translated. | UNRUN |
| Wrong-language rejection | Use the English model setting while speaking French. | An error or incorrect recognition is visible; no silent translation occurs. | UNRUN |
| Password protection | Focus a Windows credential/password field and hold the hotkey. | Dictation refuses before microphone capture; no text appears. | UNRUN |
| Unknown provider | Try an app that does not expose UIA `IsPassword=false`. | Dictation refuses rather than guessing. Record the app and UIA properties. | UNRUN |
| Focus change | Start in Notepad, then focus another app before release. | Nothing is inserted into the new app. | UNRUN |
| Modifier release | Release the letter while still holding Ctrl/Alt, then release the modifiers. | Insertion waits until modifiers are up; Esc discards the pending text. | UNRUN |
| No Enter or controls | Dictate separate sentences and punctuation. | No Enter, Tab, shortcut, message send, or clipboard write occurs. | UNRUN |
| Worker unload | After each utterance, inspect processes and RAM. | The utterance's worker has exited; no speech model remains resident while idle. Record private working set, not just model file size. | UNRUN |
| Duration bounds | Hold for more than 60 seconds. | Capture stops with a visible limit error; memory remains bounded. | UNRUN |
| Hotkey conflicts | Start Clipboard, JARVIS, Search, and Dictation with conflicting settings. | Dictation refuses the conflict; no existing registration is overridden. | UNRUN |
| DPI and contrast | Test 100%/150%/200% scaling and High Contrast. | `MIC ON` remains readable and the overlay never takes focus. Record screenshots only in the isolated session. | UNRUN |
| Screen reader | Repeat with the owner's screen reader. | Status text is perceivable and does not trap focus. | UNRUN |
| Elevated app | Try an elevated editor without elevating Dictation. | UIPI may block insertion; the error is visible and no bypass is attempted. | UNRUN |
| Games/anti-cheat | Only with explicit owner approval in an isolated test. | No crash, ban, overlay conflict, or input anomaly. Otherwise leave untested and do not use. | UNRUN |
| Reversal | Quit with Ctrl+C and restart. | Capture/worker cleanup completes; no autostart, service, or registry change remains. | UNRUN |

Record Windows build, CPU/GPU, RAM, microphone, app versions, Dictation commit, language, actual behavior, and any error text. Do not paste recordings, transcripts, credentials, or other sensitive content into the PR.
