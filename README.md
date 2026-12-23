# aoc-tui

<p align="center">
  <img src="assets/logo.svg" alt="logo" width=400 />
</p>

A terminal UI for [Advent of Code](https://adventofcode.com).

Browse years/days, view the puzzle text with basic HTML styling, download your
personal input, edit a solution in your `$EDITOR`, run it, and submit answers —
all from one TUI. You can also solve elsewhere and just enter the answers.

This is a modular Rust rewrite of the original single-file `rust-script`:

<https://codeberg.org/Vaishnav-Sabari-Girish/dotfiles/src/branch/main/zsh/.local/bin/aoc.rs>

## Features

- Year / day picker with star progress
- Puzzle description rendered with colours (headings, code, emphasis, links)
- Personal input download (requires session cookie)
- Edit solution in `$VISUAL` / `$EDITOR` (creates a template if missing)
- Run the solution (stdin = input, stdout = answers)
- Submit part 1 / part 2 answers, from your code's output or typed/pasted in
- Clipboard support for puzzle / input / output (`y`)
- Share with a message.
- Multiple language presets (D, C, C++, Rust, Python) + custom
- Config and session stored under `~/.config/aoc/`
- Calendar
- Private leaderboard viewer (`B`)
- Global stats viewer (`T`)

## Requirements

- Rust toolchain (`cargo`)
- A terminal that supports the usual TUI features
- Optional clipboard helpers: `wl-copy`, `xclip`, `xsel`, `pbcopy`, or
  `clip.exe`  
  (falls back to OSC 52)

## Installation

### AUR

[![AUR package](https://repology.org/badge/version-for-repo/aur/aoc-tui.svg)](https://repology.org/project/aoc-tui/versions)

#### Build

```bash
# Using yay
yay -S aoc-tui

# Using paru
paru -S aoc-tui
```

#### Pre-built binary

```bash
# Using yay
yay -S aoc-tui-bin

# Using paru
paru -S aoc-tui-bin
```

### COPR

[![Copr build status](https://copr.fedorainfracloud.org/coprs/vaishnavs/aoc-tui/package/aoc-tui/status_image/last_build.png)](https://copr.fedorainfracloud.org/coprs/vaishnavs/aoc-tui/package/aoc-tui/)

`aoc-tui` is now available in Fedora COPR repositories

```bash
sudo dnf copr enable vaishnavs/aoc-tui
sudo dnf install aoc-tui
```

### Crates.io

```bash
cargo install aoc-tui
# OR
cargo binstall aoc-tui
```

### From source

```bash
git clone https://github.com/craftty-org/aoc-tui
cd aoc-tui
cargo run --release
```

OR

```bash
cargo install --git https://github.com/craftty-org/aoc-tui
```

## Session cookie

Press **S** and paste your Advent of Code session cookie  
(or export `AOC_SESSION`).

It is saved to `~/.config/aoc/.session`.

## Language

Press **L** to choose a preset:

| Language | Extension | Run command                                      |
|----------|-----------|--------------------------------------------------|
| D        | `.d`      | `dub run --single --quiet {file}`                |
| C        | `.c`      | `gcc -O2 -o sol_bin {file} -lm && ./sol_bin`     |
| C++      | `.cpp`    | `g++ -O2 -std=c++20 -o sol_bin {file} && ./sol_bin` |
| Rust     | `.rs`     | `rust-script {file}`                             |
| Python   | `.py`     | `python3 {file}`                                 |

Choice is saved in `~/.config/aoc/config`.

You can add languages in the file as follows :

```ini
[Go]
ext = go
cmd = go run {file}

[Odin]
ext = odin
cmd = odin run {file}
```

## Keybindings

### Picker

| Key        | Action                |
|------------|-----------------------|
| ↑ / k      | Move up               |
| ↓ / j      | Move down             |
| ← / h / Tab| Switch pane           |
| → / l      | Switch pane           |
| Enter      | Open selected day     |
| L          | Language picker       |
| S          | Set session cookie    |
| q / Esc    | Quit                  |
| c          | Display Calendar      |
| B          | Private leaderboard   |
| T          | Global stats          |

### Day view

| Key          | Action                                            |
|--------------|---------------------------------------------------|
| p / i / o    | Puzzle / Input / Output tab                       |
| Tab / ← →    | Cycle tabs                                        |
| j / k        | Scroll                                            |
| Space / PgDn | Page down                                         |
| PgUp         | Page up                                           |
| g / G        | Top / bottom                                      |
| e            | Enter answers, or write code (`$EDITOR`)          |
| r            | Run solution                                      |
| 1 / 2        | Submit part 1 / part 2                            |
| y            | Copy current tab to clipboard                     |
| Y            | Share your progress (Gives copy-pasteable message)|
| B            | Private leaderboard                               |
| T            | Global stats                                      |
| R            | Refresh puzzle + stars                            |
| [ / ]        | Previous / next day                               |
| L            | Language picker                                   |
| S            | Set session cookie                                |
| q / Esc      | Back to picker                                    |
| ?            | Expand help                                       |

## Data layout

```text
~/.config/aoc                    
├── config                # lang / ext / cmd
└── .session              # session cookie
```

## Solution contract

Your program must:

1. Read the puzzle input from **stdin**
2. Print the part 1 answer on the **first line**
3. Print the part 2 answer on the **second line**

Templates for each language already do this.

## Development

Enable the repository's git hooks (typos, rustfmt, clippy, rumdl):

```bash
git config core.hooksPath .githooks
```

## Images

### Splash Screen

![splash](./assets/splash.png)

### Main UI

![out](./assets/landing.png)

![lang](./assets/lang.png)

![calendar](./assets/calendar.png)

### Problem Statements

#### Problem screen

![problem](./assets/problem.png)

![inputs](./assets/inputs.png)

![outputs](./assets/output.png)

### Leaderboard and Global Stats

![lb](./assets/leaderboard.png)

![stats](./assets/stats.png)

### Acknowledgements

[Advent of Code](https://adventofcode.com) is an annual Advent calendar of
programming puzzles created and run by
[Eric Wastl](https://twitter.com/ericwastl)
([@topaz](https://github.com/topaz)). All puzzle text, inputs, and the Advent of
Code name and branding belong to him. Many thanks to Eric, the AoC team, the
beta testers, and the sponsors who keep it running and free for everyone.

`aoc-tui` is an unofficial, fan-made client. It is not affiliated with or
endorsed by Advent of Code. It only fetches your own puzzle text and inputs from
adventofcode.com using your personal session cookie. It does not bundle, store
in the repo, or redistribute any puzzle content. This tool follows the
[AoC automation guidelines](https://old.reddit.com/r/adventofcode/wiki/faqs/automation):

- **Cache inputs** – personal inputs are written to `input.txt` on first
  download and reused thereafter. Puzzle/calendar HTML is also cached on disk.
- **Throttle requests** – every outbound HTTP call is spaced at least 2 seconds
  apart.
- **User-Agent** – every request sends
  `User-Agent: aoc-tui (rust) personal use`.

Please don't commit your puzzle inputs to public repos.

If you enjoy AoC, consider supporting it at <https://adventofcode.com/support>.

### Credits

Original single-file `rust-script` implementation:

<https://codeberg.org/Vaishnav-Sabari-Girish/dotfiles/src/branch/main/zsh/.local/bin/aoc.rs>

This repository is a modular conversion of that script into a proper Cargo
binary crate.

(c) 2026, [Vaishnav-Sabari-Girish](https://vaishnavs.is-a.dev/)

Released under the GPL-3.0 license (See [LICENSE](./LICENSE)).
