# Worklog — draft 2

Worklog is a personal, local-first work journal. It should take a shortcut, a
sentence and Enter to record something without breaking concentration. At the
end of the week, it should be easy to fill in missing context. Months later,
it should be possible to find the evidence behind a résumé bullet or a
performance review.

This draft supersedes draft 1 and builds on [the original idea](Worklog%20app.md).
The v1 scope below is agreed. **Proposals** are defaults to try. **Experiments**
need feedback or measurements before a decision.

## V1 scope

- Linux first, with COSMIC as the first desktop to test. Quick capture and
  weekly review share one local log with a small CLI.
- One Markdown file per entry, optional tags with autocomplete, editable work
  dates, full-history search, filtering and Markdown export.
- An ordinary tag can mark highlights. Test ways to reflect on the week and
  summarize a project without adding required fields to capture.
- No accounts, hosted service, built-in sync, LLM calls, credentials, numeric
  importance levels or drag-and-drop organization. The CLI is the v1 interface
  for agents. Leave MCP, HTTP and remote access out of v1.

## Quick capture

### COSMIC shortcut and window behavior

For a real COSMIC shortcut, open **COSMIC Settings → Input devices → Keyboard → Keyboard shortcuts
→ Custom shortcuts → Add shortcut**. Name it “Worklog capture”, enter the
absolute path to the executable followed by `capture`, and choose an unused key
combination. COSMIC owns the binding. Worklog needs no shortcut settings in v1.
See [System76's shortcut guide](https://support.system76.com/support/pop-cosmic-keyboard-shortcuts)
and [COSMIC's custom shortcut controls](https://github.com/pop-os/cosmic-settings/blob/master/i18n/en/cosmic_settings.ftl).

- Show a small floating window on the active monitor and workspace. Focus the
  body immediately. Leave the existing tiled layout intact.
- A repeated shortcut brings back the same capture session with its contents
  intact. Never open a second copy or switch to the review window's workspace.
- On successful save or pause, dismiss capture and return to
  the previous application. On save failure, keep all input visible and offer
  retry. Never report success before the write succeeds.
- Save a single shared draft at `drafts/current.json` after 15 seconds of
  inactivity and immediately on focus loss or window close. Autosave keeps
  capture open and shows “Draft saved” after a successful local save of
  nonempty input. Switching away closes capture and leaves the new app focused.
  Opening tag suggestions stays within capture.
- Restore the body, confirmed tags, incomplete tag text, date as typed, active
  field and caret on the next invocation. Keep the unconfirmed tag editable.
  Empty input, successful submission and Clear leave no draft.
  Device handoff relies on external sync finishing before the next open.

COSMIC's [shortcut launcher](https://github.com/pop-os/cosmic-comp/blob/master/src/input/actions.rs#L1007-L1033)
associates an activation token with the active workspace on the active output.
Its [window placement logic](https://github.com/pop-os/cosmic-comp/blob/master/src/shell/mod.rs#L2833-L2900)
can use that context for new windows. Treat this as a useful default to verify.
[Wayland activation](https://wayland.app/protocols/xdg-activation-v1) leaves
the final decision to the compositor. Check that the launch context reaches
the capture window, including when an existing process handles the shortcut.

### Keyboard interaction

The only required input is a nonblank body. The shortest path is **shortcut →
type → Enter**. The optional path is **shortcut → type → Tab → tags → Tab →
date → Enter**. Keep the optional fields visible but secondary.

| Input | Result |
| --- | --- |
| Enter in the body | Save with the current tags and work date. |
| Shift+Enter or multiline paste | Insert the text and line breaks in one entry. Pasting never submits. |
| Tab / Shift+Tab | Move between body, tags and date in either direction. |
| Type in tags | Suggest existing tags as you type. Allow new ones. |
| Tab from tags | Commit the pending tag and move to date. |
| Enter in tags | Accept a highlighted suggestion and keep typing. Otherwise save with the pending tag. |
| Enter in date | Save with the chosen date. Keep an invalid date editable and explain the error. |
| Escape | Close an open popup first. Otherwise save the draft and close capture. |
| Clear | Discard the draft, reset all fields and return focus to the body without closing. |

Space commits a tag as a bubble and keeps focus in the field. The popup
starts with no selection. Up and Down highlight a suggestion. Enter or
Space accepts it, and Tab accepts it and moves to the date. Clicking a
suggestion also adds it. Ignore duplicates. Click a bubble to remove it,
or press Backspace in an empty tag field to remove the last one. Use the
same controls when editing. Load suggestions independently of opening the
body field.

Tags live in a separate field. Preserve `#4312`, `C#`, `#include` and literal
hashtags in the body exactly as typed. Never extract tags from prose.

### Renderer and responsiveness

Use GTK4 on Linux. Capture starts on demand with Cairo by default and respects
an explicit `GSK_RENDERER` at launch. Leave the review renderer open until the
timeline can be tested with realistic data. Separate invocations can use
different renderers without changing a running window.

- **Proposed target** — on repeated use, accept keyboard input within **100 ms**
  of the shortcut in at least 95% of trials. Aim for **50 ms**. Measure from
  shortcut activation until the focused body can receive text. Record first
  visible frame separately. Process startup alone misses part of the wait.
- Start by launching on demand. Report first launch after login separately
  from repeated process launches. If needed, compare reopening a resident
  window and record its idle memory cost. Report median and 95th percentile
  for repeated trials, along with trial count and machine details.
- Type immediately after the shortcut. Check the first character and the
  complete string, including whether any text reached the previous app.
  Aim for zero missed or misdirected keys. Treat each occurrence as a
  usability failure even when timings look good.
- Exercise two monitors, different workspaces, tiling on and off, review open
  elsewhere, repeated shortcuts and switching away mid-entry. Verify focus
  restoration as well as placement.
- Keep log scans, tag loading and review initialization off the path to first
  input. The [initial nested COSMIC test](README.md#first-latency-comparison)
  measured 84 ms at the 95th percentile for keyboard focus with Cairo.
  Verify first-frame timing and early keystrokes separately on real hardware.

## Entries and storage

| Field | Rule |
| --- | --- |
| `id` | Stable, generated UUID. Editing, moving or renaming a file preserves it. |
| `created_at` | Immutable creation timestamp including UTC offset. |
| `date` | Editable local calendar date of the work. Defaults to today. |
| `body` | Free-form Markdown. The first nonblank line can serve as a preview. |
| `tags` | Zero or more distinct labels. |

Derive weeks from `date`, Monday through Sunday. A work date stays fixed when
the user changes time zones. Calendar years and inclusive date ranges also
use `date`. Moving an entry changes only its work date. For example, work
done on December 31 and logged on January 4 belongs in the previous year's
export and the week containing December 31.

### File layout

Store saved entries under `entries/` in the journal root. Only this subtree
is scanned for journal entries. Use one directory per **creation year**, with no month or week
subdirectories. A file keeps its path when the work date changes. The example
below records work on December 31, 2026, captured on January 4, 2027.

`worklog/entries/2027/2027-01-04_091530_31ff60fb.md`

```markdown
---
id: 31ff60fb-58bc-48f6-8a5e-e2c280987fb4
created_at: 2027-01-04T09:15:30+01:00
date: 2026-12-31
tags: [backend, security]
---

Finished migrating the authentication service
- Removed legacy cookie sessions
- Verified the rollout in PR #4312
```

The filename is a browsing aid. Frontmatter determines identity and dates.
Never overwrite an existing file on a name collision. Search and export must
consider entries outside the requested year's folder, including backdated
work. The review tree is independent of the directory layout.

At ten entries per working day, a year holds roughly 2,500 files. Try year
folders first. If manual browsing gets unwieldy, add creation months. Week
folders complicate month and year boundaries. Reconsider SQLite with Markdown
export if querying or file maintenance becomes a measured problem and direct
editing matters less.

### Reliability

- Write atomically. Concurrent additions must produce distinct entries.
- Preserve unknown frontmatter fields and Markdown details on edit. Detect
  stale edits before replacing a changed file and keep the user's changes
  available for reconciliation.
- Report malformed files and duplicate IDs with their paths. Keep valid entries
  usable and flag incomplete exports. Never silently rewrite broken files.
- Users may sync their directory with external tools. Independent additions
  reduce contention. Two edits to the same entry can still conflict.

## Review and reflection

Start at the current week, grouped by day, newest first. Support browsing old
weeks, jumping back to today, adding to a past day, editing body and tags
inline, moving by date and deleting. Search across the whole history even when viewing
one week. Combine text, tag and inclusive date filters. Preview and copy the
matching entries as Markdown. Start with in-memory substring search and
measure before adding an index.

Within each work date, sort by capture timestamp, newest first. Show the
capture time only when the calendar date of `created_at` in its recorded
offset matches `date`. Otherwise show a calendar icon with the full capture
timestamp and offset in its tooltip.

### Reading Markdown

Render bold, italic, strikethrough, inline code, web links, and ordered and
unordered lists in the timeline. Keep single line breaks. Style the
first line as a title for ordinary notes, but keep a list starting on the
first line intact. Recognize pasted
HTTP and HTTPS URLs as well as Markdown links. Open links only on user
activation. Never fetch images or interpret embedded HTML.

Capture and editing use Markdown source. Rendering must leave the saved
entry unchanged.

### Timeline and navigation

Use one continuous timeline with sticky date headings across week boundaries.
Keep the title bar short. In the toolbar below it, place the sidebar toggle
immediately before the previous and next week arrows, followed by Today.

Show the year → month → week tree initially. Toggle it with the toolbar
button or Ctrl+B without losing the reading position. List each week once
under its Monday's year and month. Choosing a week scrolls to it, and
scrolling updates the selection.

Try finding an old project by keyword, browsing a week spanning two months,
moving a late entry, adding an outcome to Friday's notes and copying a year's
project highlights.

### From notes to accomplishments

At weekly review, try adding outcomes, numbers and links to existing entries.
Test the ordinary tag `highlight` and a mock star that toggles it. A star
should require no new storage field. Keep reflection optional.

A useful annual summary groups related entries into accomplishments and
distinguishes the project's outcome from the author's contribution. Highlighting
alone can miss supporting work. Try consistent project tags and export the
related entries across the full date range, including unstarred details.

For example, three notes about profiling CI, parallelizing tests and verifying
the rollout could support one line such as “Delivered the CI speedup. I
parallelized integration tests and verified that build time fell from 18 to
7 minutes.” Only claim delivery or measured impact when the notes support it.

V1 exports the selected evidence as Markdown. Try summarizing a reviewed
export manually or with an external agent. Compare grouping by project tags
with inferring projects from the text alone, including entries without tags.
Check whether related work rolls up together, unrelated work stays separate
and important contributions survive. Use those results to decide whether
dedicated project grouping or a digest command would help.

## Architecture and CLI

Use a Rust core shared in-process by the GTK4 UI and CLI. The store creates
entries, reads files and scans the journal. Capture manages its own draft.
Add editing, deletion and stale-edit handling with the review UI.
The core owns validation, date grouping, filtering and Markdown export.

| Proposed command | Purpose |
| --- | --- |
| `worklog` | Open review. |
| `worklog capture` | Open or resume quick capture. |
| `worklog add "Fixed flaky tests" --tag ci --date 2026-02-05` | Record an entry. Date and repeatable tags are optional. |
| `worklog list --week` | Show the current week. |
| `worklog list --year 2026 --tag ci --format markdown` | Export a filtered calendar year to standard output. |
| `worklog list --from 2026-02-01 --to 2026-02-28` | List an inclusive range. |

Use the same journal for all commands and windows. `WORKLOG_ROOT` overrides
`$XDG_DATA_HOME/worklog`. If `XDG_DATA_HOME` is unset, empty or relative,
use `~/.local/share/worklog`. Skip a separate configuration file initially.

## Linux packaging (planned)

Start with a Debian package for Pop!_OS and Ubuntu. Use `cargo-deb` with
package metadata and assets declared in `Cargo.toml`. Build against the
oldest supported system GTK (4.14) and verify the generated runtime
dependencies. Keep frosting conditional on GTK and compositor support.
Use the system libraries, with no bundled GTK runtime.

| Installed file | Purpose |
| --- | --- |
| `/usr/bin/worklog` | One executable for review, capture and CLI commands. |
| `/usr/share/applications/worklog.desktop` | Launch Review by default and offer Capture as a desktop action. |
| `/usr/share/icons/hicolor/scalable/apps/worklog.svg` | Scalable Worklog launcher icon. |

Before packaging, add `$XDG_CONFIG_HOME/worklog/config.toml` (normally
`~/.config/worklog/config.toml`) so desktop launches and terminal commands
can share settings without relying on shell startup files. Environment
variables override configuration, which overrides built-in defaults. In
particular, resolve the journal from `WORKLOG_ROOT`, then the configured
root, then the existing XDG data default. Keep machine-specific paths out
of the package. A COSMIC shortcut can invoke `worklog capture` directly.

Build with `cargo deb`. Install the resulting local file with
`sudo apt install ./target/debian/<package>.deb` so APT resolves dependencies.
Test a fresh install, upgrade and `sudo apt remove worklog` on a clean system.
Verify that the launcher, shortcut and CLI use the same journal, and that
installation, upgrades and removal leave entries, drafts and user settings
untouched.

## Delivery plan

1. **Prove capture on COSMIC.** Use the GTK4 prototype for a week and record
   friction, including how draft restoration feels. Add Markdown persistence
   and CLI add/list commands.
2. **Test review.** Use the timeline for several weeks. Test navigation,
   search and filtering, then add editing, dates and tag autocomplete.
3. **Test recall.** Finish filtered Markdown export. Try weekly reflection,
   highlights and a monthly project summary against real entries.
4. **Reassess.** Use observed friction and measurements to choose follow-ups.

## Further improvements

- Restore explicitly discarded drafts, undo or redo edits and deletions, and
  quickly correct the last saved entry directly from capture.
- App-managed shortcuts if desktop configuration proves cumbersome.
- A dedicated star, project grouping or digest if review experiments justify it.
- A search index, month folders or SQLite with export if scale warrants it.
- Native macOS and Windows clients sharing the Rust core. SwiftUI is a
  candidate for macOS. Leave the Windows toolkit open.
- MCP over stdio if a real agent workflow needs more than the CLI. Revisit
  remote access separately only if a concrete use case arises.
