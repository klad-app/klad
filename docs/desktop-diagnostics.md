_Last updated: 2026-12-26 21:10_

# Desktop diagnostics

Use the EU desktop project in PostHog. The website has a separate organization. Exclude events where `synthetic` is true when measuring releases.

This page is about startup and error reports. The events of a trial build, their own consent and how to read them are in `docs/trial.md`. They share the project, the sender and the rules against IDs and profiles, and nothing else: neither setting changes the other.

## Check startup

Compare `editor_launched` with `editor_ready` by `$app_version`, `$os` and `edition` (`full` or `trial`; reports from before 1.0.9 have none). Each launch gets a new random distinct ID shared across Windows graphics attempts. Count distinct IDs to count launches. This cannot measure returning users.

Look up one launch by its distinct ID in Activity. Use `occurred_at` to order reports that arrived late. A graphics failure followed by a ready event means a fallback worked. A missing ready event alone cannot establish a crash. Reports can arrive on the next launch or never arrive if the app stops and is never opened again.

## Investigate errors

In Error Tracking, inspect the exception value and `$issue_name`. The app groups issues by category and exit code or source location.

- `GraphicsStartupFailure` records a failed Windows attempt before graphics initialization completed. Check `graphics` for the selected adapter or the attempted backend if selection failed.
- `EditorProcessExit` records an abnormal Windows child exit after graphics initialization. The hexadecimal exit code alone cannot identify the faulting DLL.
- `EditorStartupError` records an error starting the editor.
- `RustPanic` and `EditorError` include a source filename and line when available. Check the source at the reported version. The first five editor error notifications per process are reported.

One failure may produce both a panic and a process exit. Native macOS crashes can bypass the panic hook. For a stack trace or detailed message, request the local crash or support report separately.

## Keep our own tests out

Reports are marked `synthetic` when one of these is true:

- the version has a dash (a test version such as `1.0.9-test`)
- `KLAD_SYNTHETIC=1` is set where klad starts, or was set when it was built (`KLAD_SYNTHETIC=1 just app trial`; a run of the `release` workflow by hand does it)
- the file `telemetry/synthetic` exists in klad's settings folder. This is the one to use on a computer we test on, because an app opened from the Dock or by an agent app does not see the variable: `mkdir -p ~/Library/Application\ Support/klad/telemetry && touch ~/Library/Application\ Support/klad/telemetry/synthetic`, or `%APPDATA%\klad\telemetry\synthetic` on Windows.

Debug builds send nothing.

## Control reporting

Diagnostics require both `KLAD_SITE=https://klad.studio` and a public PostHog project token in `KLAD_POSTHOG_TOKEN` at compile time. Without a project token, the app skips collection and hides the setting. Debug builds and tests skip automatic collection.

On macOS, `just app` reads the token from Keychain service `klad-desktop`, account `KLAD_POSTHOG_TOKEN`. To configure another release Mac, run `security add-generic-password -s klad-desktop -a KLAD_POSTHOG_TOKEN -w` and enter the project token at the prompt. An explicit environment variable overrides Keychain. Use `KLAD_POSTHOG_TOKEN='' just app` to package without reporting. The Windows workflow reads the same named secret from the GitHub `release` environment during the build step. Both test and production installers from that workflow use it. The token can be extracted from the binaries. Never supply a personal API key.

In Settings under Updates, clear **Share startup and error reports** to persist the opt-out and clear pending events. Set `KLAD_NO_TELEMETRY=1` before starting the process to suppress reporting for that run.

The background sender retries queued events when another event arrives. It keeps the newest 64 records under seven days old when processing the queue. Event IDs survive retries. The app excludes raw messages, logs, document paths and drawings, and requests no person profiles or GeoIP enrichment.
