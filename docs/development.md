# Developing bones-ui

bones-ui is built with [GPUI Kit](https://gpui-kit.com/). It reads and writes
bones projects through the `bones-core` and `bones-search` crates.

```sh
cargo run --release -- [PROJECT_DIR] [--light|--dark] [--done] [--select BONE_ID] [--query TEXT] [--no-semantic]
cargo test
```

## Dependencies

bones-core and bones-search come from crates.io. `Cargo.lock` started as a
copy of bones' lockfile, so the crates they share (notably `ort`, held at
rc.13) match what bones builds with. Update bones crates with
`cargo update -p bones-core -p bones-search` instead of a full
`cargo update`.

## Code

- `src/model.rs`: snapshot loading, views, filter, sort and nesting (ported from
  the TUI), detail and link loading.
- `src/actions.rs`: event writers (ported from the TUI's `actions.rs`), plus the
  logic that applies link changes.
- `src/search.rs`: two-tier hybrid search.
- `src/graph.rs`: layered layout for the dependency graph (pure, unit tested).
- `src/shell.rs`: window root; switches projects, shows the welcome screen.
- `src/settings.rs`: recent projects and saved preferences.
- `src/app/mod.rs`: state, key bindings, inline edits, dialog plumbing.
- `src/app/{sidebar,list,inspector}.rs`: the three panes.
- `src/app/graph.rs`: the graph pane that replaces the list with `v`: pan,
  zoom, edge painting.
- `src/dialogs.rs`: bone form, close/reopen note, link picker, link editor.
- `src/icons.rs`: the Lucide icons the app adds to GPUI Kit's default set, and
  the icon and color for each state, kind and priority.
- `src/theme.rs`: appearance, zoom and density tweaks over GPUI Kit's default
  theme.
- `src/ui_tests.rs`: headless GPUI Kit tests that press real keys, open real
  menus and check the projection.

## Behavior notes

- The project is the nearest ancestor of `PROJECT_DIR` that holds `.bones/`.
  Without `PROJECT_DIR` it is found from the current directory, then from the
  most recent project in settings, else the welcome screen opens.
- The list and details reload when the projection changes. Like the TUI, the
  app checks every 2 seconds.
- The details pane is hidden by default. Its state, the sidebar state, folded
  sidebar groups, the label setting and the zoom level are saved in
  `settings.json`.
- The sidebar collapses to icons below 1100 px wide (scaled by zoom) unless
  the user has set it with Ctrl+B. When it is collapsed, the list toolbar
  shows the project name and menu.
- The graph shows the bones the list would, folded ones included, but leaves
  out any with no link to another bone in the view. It is laid out again
  whenever the list is recomputed; that takes about 12 ms (release) for
  ~650 linked bones and 1,500 edges.
- Label colors come from a hash of the label name, so each label has the same
  color everywhere.

## Screenshots

```sh
scripts/screenshots.sh
```

This rebuilds the WebP images in `docs/screenshots/` that the README shows.
It makes a demo project in `/tmp/bones-ui-demo`, opens a release build on it
once for each image with its own settings, captures the window at 1440×900 and
converts the capture with ImageMagick. Your projects and settings are not
used. It needs the niri compositor for the window capture, and niri also
copies each capture to the clipboard. To add or change an image, edit the
`shot` calls at the end of the script.

## Social preview

```sh
scripts/social.sh
```

This builds `docs/social.png` (1280×640) from the dark screenshot, so run
`scripts/screenshots.sh` first when the app's look changes. GitHub has no API
for the social preview: upload the file in the repository's Settings, under
General > Social preview. It needs ImageMagick and the Inter font.
