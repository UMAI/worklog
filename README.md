# Worklog capture prototype

Open the GTK4 capture window on Linux with

```sh
./target/release/worklog capture
```

The window exits on save, pause or cancellation. Repeating the command while
it is open requests focus through the desktop session bus. Existing shortcuts
using `capture --gtk` still work.

## Try it on COSMIC

In **Settings → Input devices → Keyboard → Keyboard shortcuts → Custom
shortcuts**, create a shortcut using the absolute command printed below.

```sh
echo "$PWD/target/release/worklog capture"
```

Capture defaults to Cairo. To try the OpenGL renderer on GTK 4.14, close the
capture window and launch a new process with a renderer override.

```sh
GSK_RENDERER=ngl ./target/release/worklog capture
```

| Input | Effect |
| --- | --- |
| Enter | Save from any field. Blank bodies and invalid dates keep the window open. |
| Shift+Enter, multiline paste | Insert lines into the same entry. |
| Tab, Shift+Tab | Cycle through body, tags and work date. |
| Comma in tags | Finish a tag and start another. |
| ↑ / ↓ in tags | Select a suggested tag. Press comma, Tab or Enter to accept. |
| Date | Enter YYYY-MM-DD or leave blank for today. |
| Escape | Dismiss suggestions first, otherwise discard the draft. |
| Switch away | Pause. Reopen capture to restore its draft. |

## Inspect the results

```sh
./target/release/worklog path
tail -n 5 "$(./target/release/worklog path)"
```

Each save appends one line to `captures.jsonl` with the timestamp, work date,
tags and body. Newlines in the body appear as `\n`. The prototype reads tags
from older entries too. Pausing keeps the draft in `gtk.draft.json` alongside
the log.

The default directory is `$XDG_STATE_HOME/worklog-prototype`, falling back to
`~/.local/state/worklog-prototype`. Set `WORKLOG_DIR` to an absolute directory
to isolate a trial. The prototype only implements capture. The Markdown store,
review UI and performance targets in [the spec](spec.md) are future work.

## First latency comparison

The test ran COSMIC inside Xvfb with software rendering on a Ryzen 7 5800X3D.
It timed a simulated shortcut press through COSMIC until the capture client
received Wayland keyboard focus (`wl_keyboard.enter`). Each trial started a new
release process and verified that a character sent immediately after focus
was saved. One warm-up per configuration was excluded. The original GTK4 trials
used the system default renderer, followed by a separate Cairo run.

| 30 launches each | Median | 95th percentile |
| --- | ---: | ---: |
| GTK4 with system default renderer | 243 ms | 252 ms |
| GTK4 with Cairo | 77 ms | 84 ms |

These are focus timings in a nested session. Hardware acceleration can change
the comparison. This test does not measure when pixels reach the monitor or
what happens to keys typed before focus arrives.

## Build

Use a recent stable Rust toolchain. On Pop!_OS 24.04, install the GTK4
development files and build the single `worklog` executable.

```sh
sudo apt install build-essential pkg-config libgtk-4-dev
cargo build --release --locked
cargo test --release --locked
```

This checkout also has a temporary, project-local build cache and development
files under the ignored `target/` directory. While they are present, you can
rebuild here without system package changes. From the repository root run

```sh
(source target/env && cargo build --release --locked --offline)
```

The cache is machine-specific. Removing `target/` removes those dependencies
and the built executables. Saved entries live separately.
