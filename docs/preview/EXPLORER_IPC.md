# Explorer requests and Preview events

## Status

Protocol version **1** and the Preview-side state machine are implemented. The current native executable uses a temporary UTF-8 JSON-lines adapter: one incoming object per stdin line and one outgoing object per stdout line. This makes the window testable without stealing Explorer focus or injecting input.

The Windows named pipe, its ACL, and the Explorer hook are **not implemented**. The target production transport remains `\\.\pipe\ExplorerPreview-<session>` with protocol `PREVIEW-IPC/1`, restricted to the current user and the expected Explorer/Preview executables. Explorer-side Space handling and adjacent-selection lookup remain later integration work. Workers use the separate bincode protocol version 3 over their own stdin/stdout pipes; they receive no Explorer path, pipe, or adapter handle. Path-based renders send only an optional shared language enum for syntax highlighting.

## Message rules

- JSON is UTF-8 with one envelope per line in the temporary adapter. Production messages will be length-prefixed.
- The JSON message cap is **64 KiB**, excluding the line ending. The adapter reads at most 64 KiB plus three bytes and fails closed on oversized input.
- Unknown fields, duplicate fields, malformed JSON, non-positive request IDs/generations, relative paths, and unsupported versions are rejected without rendering.
- Explorer error text is plain display text capped at 512 bytes. It is never HTML, a link, or a command.
- `path` is an absolute regular-file path, `size` is bytes, and `modified_unix_ms` is a signed millisecond timestamp relative to the Unix epoch. Preview checks this identity before and after rendering.
- Explorer incoming request IDs are strictly increasing. Preview outgoing request IDs are an independent sequence; a response uses a fresh Explorer request ID, not the Preview event's ID.
- Generations are positive. Preview allocates a fresh monotonically increasing generation for every outgoing open/navigation request and every PDF page load; old generations are never reused, even after `empty`, `error`, or `cancel`. A pending response must match its generation and direction. An unsolicited `open`/`navigate` must be newer than every previously issued generation. Late results are discarded by generation, file identity, and page. Navigation and close cancel the active worker.

## Explorer to Preview

The envelope is:

```json
{
  "version": 1,
  "request": {
    "type": "open",
    "request_id": 41,
    "generation": 7,
    "file": {
      "path": "D:\\LyfeOS\\example.txt",
      "size": 123,
      "modified_unix_ms": 1767225600000
    }
  }
}
```

Supported `request.type` values are:

| Type | Fields besides `request_id` and `generation` | Behavior |
|---|---|---|
| `open` | `file` | Opens the identified file at page zero. |
| `navigate` | `direction`: `previous` or `next`; `file` | Opens Explorer's adjacent selection. The generation and direction must match a pending navigation, or no navigation may be pending. |
| `empty` | none | Ends a pending navigation when no adjacent file exists; the current file and active generation remain unchanged, but that request's generation is never reused. |
| `cancel` | none | Cancels the matching pending request or active load. |
| `close` | none | Cancels work and closes Preview for the active generation. |
| `error` | `message` | Shows a concise fallback for the matching request or load. |

A navigation response looks like:

```json
{
  "version": 1,
  "request": {
    "type": "navigate",
    "request_id": 42,
    "generation": 8,
    "direction": "next",
    "file": {
      "path": "D:\\LyfeOS\\next.png",
      "size": 4567,
      "modified_unix_ms": 1767225600000
    }
  }
}
```

## Preview to Explorer

The outgoing envelope uses `event` instead of `request`:

```json
{
  "version": 1,
  "event": {
    "type": "navigate",
    "request_id": 3,
    "generation": 8,
    "direction": "next"
  }
}
```

| Event | Meaning |
|---|---|
| `open` | Space was pressed while no file or request was active; Explorer should send an `open` request for its current selection. |
| `navigate` | An arrow key was pressed; Explorer should resolve the adjacent selection and answer with `navigate` or `empty` at the same generation. |
| `cancel` | Reserved for the production adapter's explicit cancellation flow. |
| `close` | Space while active, Esc, the Close button, or the native close control dismissed Preview. |

For a file navigation, Preview cancels the old worker, emits `navigate` with a fresh generation, and waits. It does not enumerate the directory or change Explorer's selection. A valid target starts a new load; `empty` preserves the current file. PDF PageUp/PageDown navigation stays inside Preview and starts a fresh page worker. DOCX/PPTX/XLSX page navigation uses the already bounded document pages.

## Keyboard defaults

| Input | Action |
|---|---|
| Space, idle | Emit `open`. |
| Space, active | Emit `close` and close. |
| Esc / Close button | Cancel and close. |
| Left/Up | Ask Explorer for the previous file. |
| Right/Down | Ask Explorer for the next file. |
| PageUp/PageDown | Previous/next PDF or document page. |
| `+` or `=` / `-` | Zoom an image or PDF page in/out, bounded to 25–400%. |
| `0` / Reset zoom | Restore 100%. |

Every action also has a visible button where applicable. Text and errors are selectable labels; archive names and document text are not hyperlinks. Content is never opened externally without an explicit **Open in…** click. That handoff is local to Preview, emits no Explorer event, uses a fixed per-user launcher, and performs no default-app writes.

## Production integration gates

Before Explorer hooking, implement and test the named-pipe ACL, 64 KiB length prefix, cancellation/disconnect behavior, session identity, and focus return. Verify that workers inherit neither Explorer nor adapter handles. Physical Windows tests must cover keyboard focus, screen readers, 200% text scaling, high contrast, reduced motion, per-monitor DPI, and stale responses during rapid navigation. The current JSON-lines adapter is not a security boundary and must not be exposed to other users or services.
