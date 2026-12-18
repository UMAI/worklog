# Worklog

## Review the log

```sh
./target/release/worklog                              # Your journal, same as worklog review
./target/release/worklog review --demo                # Sample history in memory
./target/release/worklog review --demo --entries 1000 # Larger demo
```

`--entries N` is available only with `--demo`. It repeats the 36 sample
entries across earlier dates with fresh IDs, or truncates the sample for
smaller counts. The accepted range is 1 to 100,000.

Review loads all entries into memory for search and filtering. The timeline
uses GTK ListView to build Markdown and tag widgets only as entries approach
the viewport. It reuses measured row heights when you scroll back at the same
width.

The read-only timeline scrolls continuously across weeks with a pinned date
heading. Toggle the sidebar using the button to the left of the week arrows
or **Ctrl+B**. Choose a week under the year and month of its Monday to jump
to it. The highlighted week follows the timeline as you scroll.

The arrows jump between weeks with entries and the current week. **Today**
clears filters and returns to the current week. Entries are grouped by work
date, newest capture first within each day. When the capture date differs,
hover over the calendar icon in place of the time to see the original timestamp.
Try “Shipped the activity export” under yesterday's date in the demo.

The first line of an ordinary note is the heading. A note can also start
directly with a list.

Review renders `**bold**`, `*italic*`, `~~strikethrough~~`, inline code in
backticks, and bulleted or numbered lists. Both `[links](https://example.org)`
and pasted HTTP(S) addresses are clickable.
Capture and storage keep the original Markdown.

Search (**Ctrl+F**) matches text and tags across all weeks. Click a tag to
filter by it, or use **Filters** to combine a tag with an inclusive date range.
Try searching for `Lighthouse` or clicking `highlight` in the demo.

Review reads saved entries on opening and on refresh (**Ctrl+R**).
It never reads drafts. The demo skips the journal entirely.

## Capture an entry

Open the GTK4 capture window on Linux with

```sh
./target/release/worklog capture
```

The window exits on save or pause. Repeating the command while
it is open requests focus through the desktop session bus. Existing shortcuts
using `capture --gtk` still work.

Capture starts at 580 × 244 logical pixels and grows or shrinks vertically
as you edit. At 60% of the monitor height, the editor starts scrolling.
The width stays fixed and manual resizing is disabled.

## Choose a theme

Use **Ctrl+[** and **Ctrl+]** in capture or review to cycle backward and
forward through the themes below. The name appears briefly in the header.
Switching affects only the open window. Set `WORKLOG_THEME` to choose the
startup theme. The default is Honey.

| Value | Background | Accent |
| --- | --- | --- |
| `honey` | Honey | Deep olive |
| `straw` | Straw | Olive |
| `porcelain` | Light | Blue |
| `chalk` | Warm white | Charcoal |
| `pewter` | Cool grey | Slate |
| `carbon` | Near black | White |
| `spruce` | Dark | Mint |

```sh
WORKLOG_THEME=pewter ./target/release/worklog capture
```

For a keyboard shortcut, prefix the absolute command with `env WORKLOG_THEME=pewter`.

## Choose a font

`WORKLOG_FONT` accepts `open-sans` (default) or `noto-sans` with any theme.
Both windows use the selected font, including placeholders and buttons.
Worklog uses installed fonts, falling back to the other option and then the
system font. Close capture before switching.

```sh
WORKLOG_FONT=noto-sans ./target/release/worklog capture
```

## Try it on COSMIC

In **Settings → Input devices → Keyboard → Keyboard shortcuts → Custom
shortcuts**, create a shortcut using the absolute command printed below.

```sh
echo "$PWD/target/release/worklog capture"
```

On Wayland, GTK 4.24+ requests background blur when the compositor advertises
[`ext-background-effect-v1`](https://wayland.app/protocols/ext-background-effect-v1).
The desktop chooses the strength and can decline the request. In that case
the theme's background remains translucent. On older GTK versions, X11 or Wayland
desktops without the protocol, capture stays opaque. Worklog checks the
loaded GTK version at launch, so the same binary can use either style.

Capture and Review default to Cairo. Renderer overrides apply at launch.

```sh
WORKLOG_BLUR=0 ./target/release/worklog capture  # Force an opaque background
GSK_RENDERER=gl ./target/release/worklog capture # Try OpenGL
GSK_RENDERER=gl ./target/release/worklog review
```

| Input | Effect |
| --- | --- |
| Enter | Save, including any unfinished tag, unless a suggestion is highlighted. Blank bodies and invalid dates keep the window open. |
| Shift+Enter, multiline paste | Insert lines into the same entry. |
| Tab, Shift+Tab | Cycle through body, tags and work date. Leaving tags accepts the highlighted suggestion or the typed tag. |
| Space in tags | Add a tag and keep typing. Pasting space-separated tags works too. |
| ↑ / ↓ in tags | Highlight a suggestion. Enter or Space adds it without saving. Clicking a suggestion also adds it. |
| Backspace in an empty tag field | Remove the last tag. Click a tag bubble to remove it directly. |
| Date | Enter YYYY-MM-DD or leave blank for today. |
| Escape | Dismiss open suggestions first. Otherwise keep the draft and close. |
| Clear | Discard the draft, empty all fields and keep capture open. |
| Switch away or close the window | Save the unfinished draft and close. Reopen capture to continue. |
| 15 seconds of inactivity | Autosave and show “✓ Draft saved” for a nonempty draft. |

## Journal storage

Each save creates a UTF-8 Markdown file under `entries/<creation year>/`.
The first save creates any missing directories. Run `worklog path` to print
the journal root, even before the directory exists.

```sh
./target/release/worklog path
find "$(./target/release/worklog path)/entries" -type f -name '*.md'
```

Worklog uses `$XDG_DATA_HOME/worklog`, usually `~/.local/share/worklog`.
Set `WORKLOG_ROOT` to the absolute path of the journal root. Worklog appends
`entries/` automatically. If review is empty, check `worklog path` in the
same terminal. After changing your shell configuration, start a new shell
or reload the configuration before opening Worklog again.

The [YAML frontmatter](spec.md#file-layout) contains the UUID, creation
timestamp with offset, work date and tags. Backdating changes the work date
only. The Markdown body keeps its original formatting. Files are published
atomically and existing files are never overwritten.

On first use of the tag field, capture scans only `.md` files under
`entries/` in the background. Hidden files and directories are skipped. Invalid entries
and duplicate IDs are reported on stderr with their paths. The first file
for each ID supplies the tags.

### Shared draft

Each journal has one `drafts/current.json`. Capture restores the text,
confirmed tags, unfinished tag, date, active field and caret. Only submitting
the entry validates the date and turns unfinished tag text into a saved tag.
Saving an entry or using Clear removes the draft. “Draft saved” confirms
the local save. Your sync client handles delivery to other devices.

To switch computers, pause capture and let the journal sync before reopening
it on the other computer. Capture reads the draft when the window opens.
There is no live merging of edits across devices.

## First latency comparison

The test ran COSMIC inside Xvfb with software rendering on a Ryzen 7 5800X3D.
It timed a simulated shortcut press through COSMIC until the capture client
received Wayland keyboard focus (`wl_keyboard.enter`). Each trial started a new
release process and verified that a character sent immediately after focus
was saved. One warm-up per configuration was excluded. The original GTK4 trials
used the system default renderer, followed by a separate Cairo run.

| 30 launches each | Median | 95th percentile |
| --- | ---: | ---: |
| GTK 4.14 with system default renderer | 243 ms | 252 ms |
| GTK 4.14 with Cairo | 77 ms | 84 ms |
| GTK 4.24.2 with Cairo and a blur request | 68 ms | 72 ms |

These are focus timings in a nested session. Hardware acceleration can change
the comparison. This test does not measure when pixels reach the monitor or
what happens to keys typed before focus arrives.

## Build

Use Rust 1.92 or newer, `pkg-config` and GTK 4.14 or newer with Wayland
development files. On Pop!_OS 24.04 the standard packages are sufficient.

```sh
sudo apt install build-essential pkg-config libgtk-4-dev
cargo build --release --locked
cargo test --release --locked
```

### Optional local GTK for testing blur on Pop!_OS

When the distribution ships an older GTK, [the optional build script](scripts/build-gtk.sh)
downloads and verifies sources for GTK 4.24.2 and five dependencies, then
installs them under `target/gtk24`. It needs Meson 1.8+, Wayland 1.24+ and
wayland-protocols 1.48+. For a fresh Pop!_OS 24.04 checkout, run from the
repository root

```sh
sudo apt install build-essential curl pkg-config ninja-build python3-venv gperf \
    libgtk-4-dev libdrm-dev libexpat1-dev libjpeg-dev libtiff-dev wayland-protocols
python3 -m venv target/meson
target/meson/bin/pip install meson==1.9.1
PATH="$PWD/target/meson/bin:$PATH" bash scripts/build-gtk.sh
```

For each build, load the local library paths. The executable remembers the
absolute path to these libraries, so the shortcut needs no environment setup.

```sh
(source target/gtk24/env && cargo build --release --locked)
```

If this checkout already has the temporary development files and Cargo cache,
use `target/env` for offline builds against the system GTK. To try the local
GTK without rebuilding, set the library path for just the capture process.

```sh
(source target/env && cargo build --release --locked --offline)
LD_LIBRARY_PATH="$PWD/target/gtk24/lib" ./target/release/worklog capture
```

Removing `target/` (including with `cargo clean`) removes the local GTK
installation, build cache and executable. Saved entries live separately.
