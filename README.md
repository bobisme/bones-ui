# bones-ui

A desktop GUI for the [bones](https://github.com/bobisme/bones) issue tracker, built with
[GPUI Kit](https://gpui-kit.com/). It does everything the `bn` TUI does, laid out
like a desktop issue tracker: a sidebar of views and filters, a bone list, and
an optional details pane for the selected bone.

```sh
cargo run --release -- [PROJECT_DIR] [--light|--dark] [--done] [--select BONE_ID] [--query TEXT] [--no-semantic]
```

The project is the nearest ancestor of `PROJECT_DIR` that holds `.bones/`.
Without `PROJECT_DIR` it is found from the current directory; failing that, the
most recently opened project opens, or a welcome screen offers to open a folder.
Writes are signed with `BONES_AGENT`, then `AGENT`, then `USER`. The app follows the system light or dark appearance
unless `--light` or `--dark` is given; the sidebar's sun/moon button switches it.

## Projects

Click the project name at the top left for recent projects, **Open folder…**
(Ctrl+O, the system folder picker; any folder inside a project works) and
**Clear recent projects**. When the sidebar is collapsed, the list toolbar
shows the project name instead, with the same menu. Recent projects and the
details-pane setting are saved in `~/.config/bones-ui/settings.json` (or
under `$XDG_CONFIG_HOME`).

## Layout

- **Sidebar.** Views: Active, Ready (not blocked), Blocked, In progress,
  Backlog, Done, All bones. Each view shows a count. Below the views are filters
  for Kind, Priority and Labels; their counts are for the current view. Click a
  filter again to clear it. The chevron on a group's header folds it (remembered);
  Labels lists the 8 busiest until you click "Show all". The sidebar collapses to icons in narrow windows,
  and the panel button toggles it.
- **List.** Search (lexical first, then semantic refinement in the background),
  a sort menu, and rows with status, kind, labels, size, priority and the time
  since the last update. Parent bones have a disclosure arrow; `h`/`l` (or ←/→)
  collapse and expand them. Right-click a row, or press Shift+F10, for Edit,
  Comment, Start, Close, Archive, links and Copy id. The **View** menu turns
  label tags in rows on or off (off by default), and shows or hides the
  details and the sidebar (Ctrl+B). Each label keeps one color everywhere.
- **Zoom.** Ctrl+= (or Ctrl++) and Ctrl+- zoom the whole window from 67% to
  200%; Ctrl+0 goes back to 100%. Use Cmd on macOS. The level is remembered.
- **Details.** Hidden by default so the list gets the whole window. Space or
  the toolbar's panel button toggles it; Enter or a double-click shows it; Esc
  hides it once there are no filters left to clear. The choice is remembered.
  ← and → (or Alt+←/→, or the mouse's back/forward buttons) retrace the bones
  you reached by following links. It shows the breadcrumb of parents, title, and properties: Status,
  Priority, Size and Kind each change from a menu. Below them are the labels
  (click one to filter by it), the rendered Markdown description,
  relationships (Blocked by, Blocks, Related, Sub-bones; click to follow), and
  the activity feed with a comment box. Ctrl+Enter sends a comment;
  "Close with comment" closes the bone with that comment as the reason.

Dialogs remain for creating and editing bones (`a`, `e`), closing with a reason
(`x`), adding links (`L`) and editing links (`E`). Press `?` for every shortcut;
the TUI's keys all work.

## Code

- `src/model.rs`: snapshot loading, views, filter, sort and nesting (ported from
  the TUI), detail and link loading.
- `src/actions.rs`: event writers (ported from the TUI's `actions.rs`), plus the
  logic that applies link changes.
- `src/search.rs`: two-tier hybrid search.
- `src/shell.rs`: window root; switches projects, shows the welcome screen.
- `src/settings.rs`: recent projects and saved preferences.
- `src/app/mod.rs`: state, key bindings, inline edits, dialog plumbing.
- `src/app/{sidebar,list,inspector}.rs`: the three panes.
- `src/dialogs.rs`: bone form, close/reopen note, link picker, link editor.
- `src/icons.rs`: the Lucide icons the app adds to GPUI Kit's default set, and
  the icon and color for each state, kind and priority.
- `src/theme.rs`: appearance and density tweaks over GPUI Kit's default theme.
- `src/ui_tests.rs`: headless GPUI Kit tests that press real keys, open real
  menus and check the projection.

bones-core and bones-search come from crates.io. `Cargo.lock` started as a
copy of bones' lockfile so shared crates (notably `ort`, held at rc.13) match
what bones builds with.

## Tests

```sh
cargo test
```
