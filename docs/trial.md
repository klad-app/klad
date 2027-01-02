_Last updated: 2026-12-26 21:10_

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

## What is counted

Each install counts for itself in `trial.json` and sends each event below at most once, a day event once for each day. Comparing the counts gives the funnel, so nobody has to be followed. Every event gets a random ID of its own: two events of one person cannot be linked, and there is no person profile and no GeoIP. No event holds a drawing's name, a path, a prompt or anything from a drawing.

| Event | Sent when | Properties |
|---|---|---|
| `trial_started` | the person agreed to share | |
| `trial_day_used` | a new day is counted | `day` 1 to 3, `days_since_start`, `first_edit_by` `agent` or `person` |
| `trial_agent_worked` | an agent's first edit | `agent` (`claude-desktop`, `codex`, `claude-code`, `cursor`, `vscode`, `cli` or `other`), `day` |
| `trial_person_edited` | the person's first edit in the editor | `day` |
| `trial_person_changed_agent_work` | the person first changes something the agent drew | `day` |
| `trial_exported` | the first export | `format`, `day` |
| `trial_buy_clicked` | the first click on Get klad in each place | `place` `start`, `help` or `ended`, `day` |
| `trial_ended` | the first refused edit | `agent_worked`, `person_edited`, `exported` |
| `trial_reason_given` | an answer under the end window is clicked | `reason` `price`, `quality`, `agent_setup`, `missing_feature` or `only_looking` |
| `trial_converted` | the full klad first starts where a trial was, as the editor or for an agent app | `days_used` |

Every event also has `edition`, `$app_version`, `$os`, `system`, `occurred_at` and, from our own builds and machines, `synthetic`.

- Commands typed in a terminal count as an agent (`cli`): klad cannot tell who typed them.
- Work in the First steps drawing sends nothing.
- "Something the agent drew" is a shape, a layer or a painted frame that an agent's edit touched in the last hundred steps of the drawing's history. A new shape beside the agent's does not count.

## Consent

Nothing is queued or sent before a yes.

- Onboarding asks with a box above **Get started**. It is unticked in the EU, the EEA, the United Kingdom and Switzerland and ticked elsewhere. `crates/app/src/region.rs` has the list. klad decides from the system's region setting and time zone, never from an IP address. When either one points to a country on the list, or either one is unknown, the box is unticked.
- The choice is kept when the person presses **Get started**. Skipping onboarding is a no.
- Someone who already had klad settings is asked once in the start window, in a strip at the bottom with **Don't share** and **Share**. Neither is chosen beforehand, in any country.
- Settings > Updates changes the choice at any time. Turning it off clears what is waiting. An update never changes it.
- A trial that is only used by an agent has nobody to ask, so it sends nothing.
- What happened before the yes is not sent afterwards. `trial_ended` does sum up the whole trial.
- `trial_reason_given` goes out on its own click, and the window says so.
- `KLAD_NO_TELEMETRY=1` stops it all, and hides the boxes, the strip and the question.

Commands and MCP calls only write to a queue (`telemetry/trial` in klad's config folder). The editor or a running `klad mcp` sends it, within a minute, and keeps it when the computer is offline.

## Reading the four questions

Use the EU desktop project in PostHog, dashboard **Trial**. Every count is the total number of events, without `synthetic`.

| Question | Count |
|---|---|
| Do people start? | `trial_started`, next to the downloads klad.studio counts |
| Do they come back? | `trial_day_used` with `day` 2, divided by `day` 1 |
| Do they use all of it? | `trial_day_used` with `day` 3, divided by `day` 1 |
| Do they buy? | `trial_converted`, divided by `trial_day_used` with `day` 3 |

1. Few downloads: the pitch or the audience is wrong.
2. Many with day 1, few with day 2: the product or the setup lets them down. `trial_agent_worked` against `trial_started` shows whether the setup is the problem.
3. Many with day 3, few `trial_converted`: they like it and the price is wrong. `trial_reason_given` and `trial_buy_clicked` with `place` `ended` say more.
4. Many with day 3, many `trial_converted`: paying before trying was the obstacle.

The dashboard has these insights, all trends of the total count over the last 90 days with the filter `synthetic` is not `true`. A ratio is a formula shown as one number, which divides the totals of the period.

| Insight | Series |
|---|---|
| From trial to klad | `trial_started`; `trial_day_used` with `day` 1, 2 and 3; `trial_converted` |
| Came back | `trial_day_used` with `day` 2 / with `day` 1 |
| Used the whole trial | `trial_day_used` with `day` 3 / with `day` 1 |
| Bought after the whole trial | `trial_converted` / `trial_day_used` with `day` 3 |
| What stopped them from buying | `trial_reason_given` by `reason` |
| Clicks on Get klad | `trial_buy_clicked` by `place` |
| What they did in the trial | `trial_agent_worked`; `trial_person_edited`; `trial_person_changed_agent_work`; `trial_exported`; `trial_ended` |
| Which agent drew first | `trial_agent_worked` by `agent` |
| Does the trial start | `editor_launched` and `editor_ready` with `edition` `trial`, by `$os` |

Unique users, funnels and retention don't work here, because every event has its own ID.

Read them with care:

- They cover only people who shared their usage. People in countries where the box starts unticked will be underrepresented, so compare the counts with each other, never with the number of downloads.
- `trial_converted` comes only from people who install the full klad on the same computer and who shared their trial. Orders are the real count of sales.
- `trial_day_used` with `day` 2 or 3 can arrive without `day` 1, when someone agreed later.

## Editions

Both editions share one version number, bundle identifier and Windows app ID. The full app installs over the trial, keeps settings, recent drawings and connected agents, and never reads the trial's state to decide anything. On a Mac that is dragging the new `klad.app` onto Applications and choosing **Replace**, on Windows running the installer. The Windows installer closes a klad that is still running, also the `klad mcp` of an agent app, which may need a restart to find klad again.

A trial asks `https://klad.studio/api/appcast/trial/<major>` for updates and the full app asks `https://klad.studio/api/appcast/<major>`, both with `?os=windows` on Windows. An update keeps the days that were used.

`just release` makes and publishes both for every platform (`CONTRIBUTING.md`, Releases):

| | Full app | Trial |
|---|---|---|
| Mac | `klad-<version>-macos.dmg` | `klad-trial-<version>-macos.dmg` |
| Windows | `klad-<version>-windows-x86_64-setup.exe` | `klad-trial-<version>-windows-x86_64-setup.exe` |
| List in the bucket | `releases.json` | `releases-trial.json` |

Both lists have the same shape. Each build is asked for its edition (`klad trial --json`) before it is packed and after it is installed, so a trial can't get the full app's name or the other way round.

## Trying it

Debug builds read two variables when they run, so a trial can be played through without waiting:

```sh
export HOME="$(mktemp -d)" KLAD_EDITION=trial
KLAD_TRIAL_NOW='2027-01-04T10:00[Europe/Brussels]' target/debug/klad new a.klad
KLAD_TRIAL_NOW='2027-01-09T10:00[Europe/Brussels]' target/debug/klad trial
```

A release build ignores both. `KLAD_TRIAL_QUEUE=1` makes a debug build queue its events too, to read them; it never sends them.
