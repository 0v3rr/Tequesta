# Crash reports

A run that fails leaves a report the launcher offers to send. Nothing is sent
without the user: the report is written locally, shown, and an issue page opens
in the browser filled in with it.

## What the runtime writes

`victory_core::crash` (installed first thing in `apps/victory/src/main.rs`):

- `std::panic::set_hook` → a report on any panic (the hook chains to the
  previous one, so the console still gets the message);
- `crash::report_error(&err)` → the same report for a run that returns an error
  (a failed device, a missing file), from `main` and from the bare `play` path
  (before the window is held, so the report exists even if the console is
  closed). Only the first error of a process writes one.
- `crash::report_crash(kind, text)` → the same report for an exception of the
  title's own code that nobody handled (an access violation, a breakpoint a
  title asserts with), called from `victory_loader::crash::report` when it is
  about to end the process. It also appends to `crashes.log`, which is kept
  below 512 KiB (the oldest half is dropped past that). Only the first crash of
  a process writes one.

The launcher starts the runtime with a dedicated `VICTORY_LOG_FILE`
(`tequesta-<stamp>-runtime.log`, beside its own capture), so the report always
knows the session log and can scan it for the `host=` lines.

The file is `crash-<YYYYMMDD-HHMMSS>.txt` **beside the run's log**
(`VICTORY_LOG_FILE`), else under `%LOCALAPPDATA%\victory\logs`, and holds:

| line | what |
|---|---|
| `tequesta=` | the build (`TEQUESTA_APP_VERSION`, which the launcher passes; its own crate version otherwise) |
| `kind=` | `panic`, `error`, `crash` (an exception of the title's), or `killed` (the launcher's fallback when nothing wrote a report) |
| `os=`, `cpu=` | platform, core count, `PROCESSOR_IDENTIFIER` |
| `log=` | the log's path |
| `thread=`, `message=` | where it happened, and what it said |
| `host=` | the GPU/driver/shader-model lines, scanned from the whole log |
| `setting=` | the `VICTORY_*` variables of the run (minus `VICTORY_MENU_*`) |
| `backtrace=` | `Backtrace::force_capture()` |
| `log_tail=` | the log's last 256 KiB |

## What the launcher does (`crates/tequesta-launcher/src/crash.rs`)

On `GameEvent::Exited` with a non-zero code the launcher finds the newest
`crash-*.txt` beside the log **written since the run started** (or writes a
`kind=killed` summary itself, naming the code: `0xC0000005` is an access
violation, `0x887A0005` a removed card, and so on), appends the end of
`launcher.log` and of the title's `crashes.log` when one exists, and opens a
window: the failure's headline, the report, and five actions.

- **Open a GitHub issue** - `https://github.com/<slug>/issues/new?labels=crash&title=…&body=…`,
  opened in the default browser. The body keeps the head of the report, the
  log's last ~120 lines and the end of `crashes.log`, drops the backtrace
  frames (they do not fit a URL), and is cut at 6,000 characters with
  "(report shortened)".
- **Copy issue** - a short Markdown summary for the clipboard: build, system/GPU
  context, the error and its top frames, and the last 150 lines of the run.
- **Save report...** - a zip (`report.md`, `crash.txt`, `run.log`,
  `crashes.log`, `victory-settings.txt`).
- **Copy raw report** - the whole report, with paths redacted, to the clipboard.
- **Dismiss**.

Both the copied Markdown and every file in the zip have `%USERPROFILE%` and
`%USERNAME%` redacted.

## Why a prefilled issue and not an automatic upload

Creating an issue through the GitHub API needs a token. A token inside the
binary can be extracted by anyone and used to spam the tracker (or worse, if it
is a fine-grained token with more than `issues:write`), and a proxy means running
a service. Opening the issue page in the browser needs neither: the report goes
to the tracker with the user's own account, and the user sees exactly what is
sent before it is sent - which is also the answer to "do you want to upload
this?".

If an automatic upload is wanted later, the shape is: a small service that takes
`POST /crash` (the report in the body) and creates the issue with a token it
holds; the dialog would post the report there and then open the created issue.
The report is already a plain text file, so nothing else changes.
