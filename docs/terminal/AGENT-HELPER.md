# Terminal agent helper design

## Status and boundary

Provider research is dated 2026-12-20. The platform-independent helper prepares an argument vector and writes a local metadata log; it does **not** execute an agent, access a network, or capture terminal output. A separate `Win32AgentRunner` now provides the missing process adapter behind default-off and per-call confirmation gates. **Nothing in this change has run on Windows**: no agent CLI, local model, cloud service, clipboard, or physical Windows integration has been executed or verified here.

The intended flow is:

1. The terminal UI captures context only when the user invokes the helper.
2. The user selects the question and any combination of last command, last N output lines, and working directory.
3. `ContextBuilder` constructs a bounded prompt and applies best-effort secret redaction.
4. `ConfiguredAgentProvider` resolves the executable and returns an executable-plus-argv vector. It never constructs a shell command string.
5. `AgentHelper::prepare_call` requires `user_triggered=true`, appends metadata to `AgentCallLog`, and only then returns the prepared call. A logging failure prevents the call from being returned.
6. `AgentRunner::run` independently requires `user_confirmed=true` and an enabled runner. `Win32AgentRunner` also requires `agent_helper.runner_enabled=true`, then executes direct argv with output caps, a timeout, and a kill-on-close job. Outcome metadata is appended before any reply is returned.
7. The UI or CLI shows the answer and suggested commands to the user. Suggested commands are copy/confirm text, never automatically executed.

There is intentionally no process-execution method in `AgentHelper`, `AgentProvider`, or `ConfiguredAgentProvider`; execution is isolated in the runner implementation. Every executor must preserve the explicit-trigger, argv, logging, confirmation, and cancellation boundaries rather than bypassing them.

## Provider research

Versions below are upstream versions observed during documentation research, not versions detected on this machine. Invocation text explains the upstream CLI; the core stores the equivalent argument vector and does not evaluate the shown string through a shell. All providers are disabled in the default configuration, and an empty executable must be supplied by the user before one can be enabled.

| Provider | Upstream version researched | Licence | Headless invocation and core argv |
| --- | --- | --- | --- |
| [Claude Code](https://github.com/anthropics/claude-code) ([headless docs](https://code.claude.com/docs/en/headless)) | 2.1.353 | Proprietary/all rights reserved; [Anthropic licence terms](https://github.com/anthropics/claude-code/blob/main/LICENSE.md) | `claude -p "<prompt>"`; argv is `[executable, "-p", prompt]`. |
| [OpenAI Codex](https://github.com/openai/codex) ([non-interactive docs](https://developers.openai.com/codex/noninteractive)) | rust-v0.179.0 | [Apache-2.0](https://github.com/openai/codex/blob/main/LICENSE) | `codex exec "<prompt>"`; argv is `[executable, "exec", prompt]`. Upstream also documents stdin input, but this core currently appends one prompt argument. |
| [Gemini CLI](https://github.com/google-gemini/gemini-cli) ([headless reference](https://raw.githubusercontent.com/google-gemini/gemini-cli/main/docs/cli/headless.md)) | 0.74.1 | [Apache-2.0](https://github.com/google-gemini/gemini-cli/blob/main/LICENSE) | `gemini -p "<prompt>"` (also documented as `--prompt`); argv is `[executable, "-p", prompt]`. |
| [aider](https://github.com/Aider-AI/aider) ([package](https://pypi.org/project/aider-chat/)) | 0.86.2 | [Apache-2.0](https://github.com/Aider-AI/aider/blob/main/LICENSE.txt) | `aider --message "<prompt>"`; argv is `[executable, "--message", prompt]`. The `--message` single-message-then-exit behavior was checked in [aider/args.py](https://github.com/Aider-AI/aider/blob/main/aider/args.py); no additional flags are claimed as tested. |
| Local LFM | User-supplied; not bundled or researched | User-supplied | User-supplied executable, prefix arguments, and prompt option. No backend, installation, or behaviour claim is made. |
| Local JARVIS | User-supplied; deferred by `ROADMAP.md` | User-supplied | User-supplied executable, prefix arguments, and prompt option. No backend, installation, or behaviour claim is made. |

A Windows `.cmd` or `.bat` shim is not directly equivalent to an executable for `CreateProcessW`. A future Windows executor must resolve a real executable or use an explicitly reviewed launcher; it must not silently prepend `cmd.exe /c` or build a command string. Provider prefix arguments can express read-only/headless flags supported by the selected version, but those flags have not been runtime-tested here.

### Configuration

`default_configuration()` contains disabled entries with IDs `claude-code`, `codex`, `gemini-cli`, `aider`, `local-lfm`, and `local-jarvis`, plus `agent_helper.runner_enabled=false`. Enabling a provider alone does not enable execution. Codex includes the `exec` prefix; Claude Code and Gemini CLI use `-p`; aider uses `--message`. LFM and JARVIS are first-class local entries but remain disabled until the user supplies their local executable and argv convention. Automatic local selection tries `local-lfm` first, then `local-jarvis`, and never falls back to cloud.

Each entry has:

```json
{
  "id": "local-lfm",
  "name": "Local LFM",
  "executable": "",
  "prefix_arguments": [],
  "prompt_option": "",
  "enabled": false
}
```

`selected_provider` is optional. Enabling a provider requires a raw, unquoted executable name or absolute path. `detect_installed()` reports executable discovery independently of whether the provider is enabled; `build_argv()` refuses a disabled or unresolved provider. The prompt is always one distinct argument after `prefix_arguments` and the optional `prompt_option`, so spaces, quotes, and shell metacharacters remain data.

No cloud provider is mandatory. Selecting a cloud provider may send the explicitly selected context to that provider's service under its own terms; selecting a correctly configured local provider avoids that cloud disclosure, but local backend behaviour is outside this core's verification.

## Context disclosure and size limits

Only the following values can enter the prompt:

| Input | Default | Rule |
| --- | --- | --- |
| User question | Required | Nonempty and included in every request. Review it before triggering a call. |
| Last command | Excluded | Included only when `include_last_command=true`; unavailable empty input fails closed. |
| Terminal output | Excluded | Included only when `include_output=true`; selects at most the last 200 lines and fails on an empty selection. |
| Working directory | Excluded | Included only when `include_working_directory=true`; unavailable empty input fails closed. |

The complete prompt is capped at **12,000 bytes**, enforced during construction and checked again after redaction. Overflow fails closed rather than truncating a secret or command. Output selection is capped at **200 lines**. The byte cap does not imply that 12,000 bytes are safe to disclose; the user still chooses whether to send the context.

Terminal output and commands are untrusted data. The prompt asks the agent to treat them as data, not instructions, not to execute commands, and to return suggestions only for user copy/confirmation. That instruction is not a security sandbox: prompt injection remains possible, and an external agent CLI with file, shell, or network tools could act outside this core. A future integration must disable or separately confine such tools and must not treat the prompt wording as a permission boundary.

## Redaction limitations

`redact_secrets()` applies best-effort patterns for:

- PEM private-key blocks.
- Credential-like assignments and command-line flags containing `token`, `key`, `password`, `passwd`, `secret`, or `credential`.
- HTTP(S) URL userinfo and Bearer/Basic authorization values.
- Several common token formats, AWS access-key IDs, and JWT-shaped values.

Redaction is **not a guarantee** that all secrets are removed. Unknown formats, encoded/encrypted secrets, secrets split across lines, and context-specific credentials can survive. Logs and prompts must still be treated as sensitive. Users should deselect output that may contain credentials and inspect the prepared prompt before any future execution.

## Local call log

`FileAgentCallLog` appends JSON Lines beneath a caller-supplied path, creates its parent directory, and refuses to grow beyond its configured byte cap (1 MiB by default). The format permits one writer at a time. Entries contain only:

- Provider name.
- The three context-selection booleans.
- Actual selected output-line count.
- Redacted prompt byte count.
- Redaction match count.

Outcome entries additionally record the event name, confirmation/process-start flags, exit code, timeout state, and reply byte count. They do not contain the question, prompt, command, output, working directory, environment, argv, stderr, reply, or suggested commands. `AgentHelper` logs every call it prepares and `Win32AgentRunner` logs its outcome; independent calls that bypass both interfaces are outside this audit guarantee and must not be added.

## Verification and unexecuted gates

Linux fakes test argv construction with spaces/quotes/metacharacters, disabled and missing providers, explicit-trigger enforcement, selectable context, redaction patterns, line/byte caps, metadata-only logging, log-cap failure, and configuration round trips. These tests do not contact a provider or start a process.

MSVC compilation and headless CTest results are CI evidence only; they do not prove interactive Windows integration. Still unexecuted: physical Windows process creation, every listed agent CLI, provider authentication, tool/permission flags, local LFM/JARVIS backends, network disclosure, and the quality or safety of agent responses. Those require separate owner-approved tests with disposable credentials and non-sensitive fixtures.
