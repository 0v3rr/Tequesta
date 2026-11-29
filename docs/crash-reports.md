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

The file is `crash-<YYYYMMDD-HHMMSS>.txt` **beside the run's log**
(`VICTORY_LOG_FILE`), else under `%LOCALAPPDATA%\victory\logs`, and holds:

| line | what |
|---|---|
| `tequesta=` | the build (`TEQUESTA_APP_VERSION`, which the launcher passes; its own crate version otherwise) |
| `kind=` | `panic`, `error`, or `killed` (the launcher's fallback when nothing wrote a report) |
| `os=`, `cpu=` | platform, core count, `PROCESSOR_IDENTIFIER` |
| `log=` | the log's path |
| `thread=`, `message=` | where it happened, and what it said |
| `host=` | the GPU/driver/shader-model lines, scanned from the whole log |
| `setting=` | the `VICTORY_*` variables of the run (minus `VICTORY_MENU_*`) |
| `backtrace=` | `Backtrace::force_capture()` |
| `log_tail=` | the log's last 256 KiB |

## What the launcher does (`crates/tequesta-launcher/src/crash.rs`)

On `GameEvent::Exited` with a non-zero code the launcher finds the newest
`crash-*.txt` beside the log (or writes a `kind=killed` summary itself) and opens
a window: the failure's headline, the report, and four actions.

- **Open a GitHub issue** - `https://github.com/<slug>/issues/new?labels=crash&title=…&body=…`,
  opened in the default browser. The body keeps the head of the report and the
  log's last ~120 lines, drops the backtrace frames (they do not fit a URL),
  redacts `%USERPROFILE%` to `C:\Users\<user>`, and is cut at 6,000 characters
  with "(report shortened)".
- **Save report...** - a zip (`crash.txt`, `run.log`, `victory-settings.txt`).
- **Copy report** - the whole report to the clipboard.
- **Dismiss**.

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
