# bones-ui

A desktop app for [bones](https://github.com/bobisme/bones), the issue tracker
that lives in your git repository. Browse, search and edit your project's bones
in a native window instead of the terminal, with the same data and the same
keyboard shortcuts as the `bn` TUI.

![bones-ui in the dark theme, with a goal selected and its details open](docs/screenshots/main.webp)

## Features

- **Views for every stage of work.** Active, Ready, Blocked, In progress,
  Backlog, Done and All bones, each with a live count.
- **Filters** by kind (task, goal, bug), priority and label, with counts for the
  current view.
- **Fast search.** Keyword results appear while you type, then semantic search
  refines them in the background.
- **Goals with progress.** Sub-bones nest under their parent, with a progress
  bar showing how many are done. Folding works with the mouse or `h`/`l`.
- **Dependency graph.** Press `v` to see the current view as a graph:
  blockers to the left of what they block, related bones joined by dashed
  lines. The selected bone's blockers are marked in red and what it blocks in
  blue. Drag or scroll to move around, Ctrl+scroll to zoom, `f` to fit.
- **Full details on demand.** Open the details pane to see the description in
  Markdown, blockers, related bones, sub-bones and the activity feed. Change
  status, priority, size and kind from menus, or add a comment.
- **Follow links.** Click a related bone to go to it. Back and forward work
  like a browser: Alt+←/→ or the mouse's side buttons.
- **Live updates.** Changes from `bn`, the TUI or agents working in the same
  repository appear within seconds.
- **Several projects.** Switch between recent projects from the menu at the
  top left, or open any folder with Ctrl+O.
- **Light and dark themes** that follow your system, plus zoom from 67% to 200%.
- **Keyboard first, mouse friendly.** Every TUI key works, and right-click
  menus offer the same actions.

![The dependency graph, with the selected bone's blocker in red and the bone it blocks in blue](docs/screenshots/graph.webp)

![bones-ui in the light theme](docs/screenshots/light.webp)

## Install

You need a Rust toolchain. Then run:

```sh
cargo install bones-ui
```

To create a project to track, install the `bn` command line from
[bones](https://github.com/bobisme/bones) and run `bn init` in your repository.

## Use

```sh
bones-ui                 # the project in the current folder, or the last one you opened
bones-ui ~/src/my-app    # a specific project (any folder inside it works)
```

With no project to open, a welcome screen lets you pick a folder.

Options:

| Option | Effect |
| --- | --- |
| `--light`, `--dark` | Use this theme instead of the system's |
| `--done` | Include done bones in the list |
| `--select BONE_ID` | Start with this bone selected |
| `--query TEXT` | Start with this search |
| `--no-semantic` | Use keyword search only |

Changes you make are signed with the name in `BONES_AGENT`, else `AGENT`, else
your user name. Your recent projects and view preferences are saved in
`~/.config/bones-ui/settings.json`.

## Keyboard shortcuts

Press `?` in the app to see them all. On macOS, use Cmd where this table says Ctrl.

| Key | Action |
| --- | --- |
| `j` `k` / ↓ ↑ | Next / previous bone |
| `h` `l` / ← → | Collapse / expand |
| Alt+← / Alt+→ | Back / forward through links |
| `/` | Search |
| `a` | New bone |
| `e` | Edit |
| `c` | Comment |
| `i` | Start (move to in progress) |
| `x` | Close or reopen |
| `L` / `E` | Add link / edit links |
| `y` | Copy id |
| Space | Show or hide details |
| Ctrl+B | Show or hide the sidebar |
| `v` | Switch between the list and the dependency graph |
| `f` | Fit the graph in view |
| `s` | Change the sort order |
| `D` | Show or hide done bones |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / reset |
| Ctrl+O | Open a project |
| `q` | Quit |

## Development

See [docs/development.md](docs/development.md).

## License

MIT or Apache-2.0, at your option. See [LICENSE](LICENSE).
