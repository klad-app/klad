_Last updated: 2026-12-26 18:20_

# The trial

A trial build of klad is the complete app, free for three days of use. It is the same code and the same version as the full app, built with `KLAD_EDITION=trial`. Without that variable the build is the full app: a build from source has no trial.

## The rules

- A day counts only when something is drawn or changed on it. Looking, rendering and exporting cost nothing, and neither does the First steps drawing. The number of days is `DAYS` in `crates/trial/src/state.rs`.
- Edits less than two hours apart are one session. Only the first edit of a session can count a day, and only when its local date is not counted yet. A session that runs past midnight stays on the day it started.
- The trial can only end at the start of a session, so running work is never cut off, on the last day either.
- After the third day klad is read-only: opening, viewing, copying and exporting keep working for good. Making and changing drawings stops in the editor, the CLI and MCP alike. Undo and redo count as changes.
- When the state cannot be read, locked or written, the edit is allowed. An agent in a sandbox that cannot write to klad's config folder therefore uses no days. Through MCP it does, because klad then runs outside the sandbox.
- There is no copy protection: no licence key, no account, no check over the internet, and nothing that notices a changed clock.

A refused command exits with code 77 and changes nothing. `klad trial` prints the state, `klad trial --json` for scripts.

## Where it lives

- `crates/trial` holds the rules, with the clock and the folder passed in. `state.rs` decides, `lib.rs` keeps the file.
- The state is `trial.json` in klad's config folder, shared by the editor, the CLI and MCP. `trial.lock` guards it while it is written. An open editor writes it at most once a minute.
- The CLI asks once per command. `does` in `crates/cli/src/trial.rs` names every command as reading or changing, and a new command does not compile until it is in there.
- The editor asks in the scene, where every change to a drawing passes, and when the brush or the fill goes down.

## Editions

Both editions share one version number, bundle identifier and Windows app ID. The full app installs over the trial, keeps settings, recent drawings and connected agents, and never reads the trial's state to decide anything.

A trial asks `https://klad.studio/api/appcast/trial/<major>` for updates and the full app asks `https://klad.studio/api/appcast/<major>`, both with `?os=windows` on Windows. An update keeps the days that were used.

## Trying it

Debug builds read two variables when they run, so a trial can be played through without waiting:

```sh
export HOME="$(mktemp -d)" KLAD_EDITION=trial
KLAD_TRIAL_NOW='2027-01-04T10:00[Europe/Brussels]' target/debug/klad new a.klad
KLAD_TRIAL_NOW='2027-01-09T10:00[Europe/Brussels]' target/debug/klad trial
```

A release build ignores both.
