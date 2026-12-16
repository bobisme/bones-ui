//! The main window: sidebar, bone list, inspector and status bar.
//!
//! This module holds state, behavior and key bindings; rendering lives in
//! `sidebar.rs`, `list.rs` and `inspector.rs`.

mod graph;
mod inspector;
mod list;
mod sidebar;

use crate::actions::{self, Ctx};
use crate::dialogs::{BoneForm, LinkEditor, LinkPicker, NoteForm, NoteMode, SubmitRequested};
use crate::icons::{self, Lucide};
use crate::model::{self, DetailItem, FilterState, Row, Snapshot, SortField, View, ViewOptions};
use crate::search;
use crate::settings::Settings;
use crate::theme::{self, Appearance};
use bones_core::model::item::State;
use bones_search::semantic::SemanticModel;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogFooter,
    h_flex,
    input::{InputEvent, InputState, TextareaState},
    kbd::Kbd,
    notification::Notification,
    resizable::{h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

actions!(
    bones,
    [
        SelectNext,
        SelectPrev,
        SelectFirst,
        SelectLast,
        PageDown,
        PageUp,
        CollapseRow,
        ExpandRow,
        FocusSearch,
        FocusList,
        NewBone,
        EditBone,
        AddComment,
        ToggleClosed,
        StartBone,
        AddLink,
        EditLinks,
        CycleSort,
        ToggleDone,
        CopyId,
        ShowHelp,
        ClearFilters,
        ToggleDetails,
        ToggleGraph,
        FitGraph,
        OpenDetails,
        ToggleSidebar,
        ZoomIn,
        ZoomOut,
        ResetZoom,
        GoBack,
        GoForward,
        OpenFolder,
        Refresh,
        Quit,
    ]
);

const LIST_CONTEXT: &str = "BonesList";
const SEARCH_CONTEXT: &str = "BonesSearch";
const COMPOSER_CONTEXT: &str = "BonesComposer";
const REFRESH_EVERY: Duration = Duration::from_secs(2);

/// Hotkeys for the help dialog: (keys, what). Grouped by section.
pub const HOTKEYS: &[(&str, &[(&str, &str)])] = &[
    (
        "Navigate",
        &[
            ("j / ↓", "Next bone"),
            ("k / ↑", "Previous bone"),
            ("g / G", "First / last bone"),
            ("Ctrl+D / Ctrl+U", "Page down / up"),
            ("h / ←", "Collapse, or go to parent"),
            ("l / →", "Expand"),
            ("Alt+← / Alt+→", "Back / forward through links"),
            ("/", "Search"),
            ("Esc", "Clear filters, then hide details"),
        ],
    ),
    (
        "Act on the selected bone",
        &[
            ("a", "New bone"),
            ("e", "Edit"),
            ("c", "Comment"),
            ("x", "Close or reopen"),
            ("i", "Start (move to in progress)"),
            ("L / E", "Add link / edit links"),
            ("y", "Copy id"),
        ],
    ),
    (
        "View",
        &[
            ("Space", "Show / hide details"),
            ("Ctrl+B", "Show / hide sidebar"),
            ("Ctrl+= / Ctrl+-", "Zoom in / out"),
            ("Ctrl+0", "Reset zoom"),
            ("Enter", "Show details"),
            ("v", "List / dependency graph"),
            ("f", "Fit the graph in view"),
            ("Drag, scroll", "Move around the graph"),
            ("Ctrl+scroll", "Zoom the graph"),
            ("s", "Cycle sort order"),
            ("D", "Show / hide done bones"),
            ("Ctrl+O", "Open a project folder"),
            ("Ctrl+R", "Reload"),
            ("?", "This help"),
            ("q / Ctrl+Q", "Quit"),
            ("Ctrl+Enter", "Submit a dialog or comment"),
        ],
    ),
];

/// Cmd on macOS, Ctrl elsewhere.
macro_rules! sec {
    ($k:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $k)
        } else {
            concat!("ctrl-", $k)
        }
    };
}

/// Step the zoom, remember it, and redraw every window at the new size.
fn zoom(dir: i32, cx: &mut App) {
    let z = theme::step_zoom(dir, cx);
    Settings::update(cx, |s| s.zoom = (z != 1.).then_some(z));
    cx.refresh_windows();
}

pub fn bind_keys(cx: &mut App) {
    // Zoom works in every window and view, the welcome screen included.
    cx.on_action(|_: &ZoomIn, cx| zoom(1, cx));
    cx.on_action(|_: &ZoomOut, cx| zoom(-1, cx));
    cx.on_action(|_: &ResetZoom, cx| zoom(0, cx));
    let l = Some(LIST_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("j", SelectNext, l),
        KeyBinding::new("down", SelectNext, l),
        KeyBinding::new("k", SelectPrev, l),
        KeyBinding::new("up", SelectPrev, l),
        KeyBinding::new("g", SelectFirst, l),
        KeyBinding::new("home", SelectFirst, l),
        KeyBinding::new("shift-g", SelectLast, l),
        KeyBinding::new("end", SelectLast, l),
        KeyBinding::new("ctrl-d", PageDown, l),
        KeyBinding::new("pagedown", PageDown, l),
        KeyBinding::new("ctrl-u", PageUp, l),
        KeyBinding::new("pageup", PageUp, l),
        KeyBinding::new("h", CollapseRow, l),
        KeyBinding::new("left", CollapseRow, l),
        KeyBinding::new("l", ExpandRow, l),
        KeyBinding::new("right", ExpandRow, l),
        KeyBinding::new("/", FocusSearch, l),
        KeyBinding::new(sec!("f"), FocusSearch, None),
        KeyBinding::new("a", NewBone, l),
        KeyBinding::new(sec!("n"), NewBone, None),
        KeyBinding::new("e", EditBone, l),
        KeyBinding::new("enter", OpenDetails, l),
        KeyBinding::new("space", ToggleDetails, l),
        KeyBinding::new("v", ToggleGraph, l),
        KeyBinding::new("f", FitGraph, l),
        KeyBinding::new(sec!("o"), OpenFolder, None),
        KeyBinding::new(sec!("b"), ToggleSidebar, None),
        // Ctrl/Cmd with = or + (shift-=) zooms in; with - out; 0 resets.
        KeyBinding::new(sec!("="), ZoomIn, None),
        KeyBinding::new(sec!("+"), ZoomIn, None),
        KeyBinding::new(sec!("shift-="), ZoomIn, None),
        KeyBinding::new(sec!("-"), ZoomOut, None),
        KeyBinding::new(sec!("0"), ResetZoom, None),
        KeyBinding::new("alt-left", GoBack, l),
        KeyBinding::new("alt-right", GoForward, l),
        KeyBinding::new("c", AddComment, l),
        KeyBinding::new("x", ToggleClosed, l),
        KeyBinding::new("i", StartBone, l),
        KeyBinding::new("shift-l", AddLink, l),
        KeyBinding::new("shift-e", EditLinks, l),
        KeyBinding::new("s", CycleSort, l),
        KeyBinding::new("shift-d", ToggleDone, l),
        KeyBinding::new("y", CopyId, l),
        KeyBinding::new("shift-/", ShowHelp, l),
        KeyBinding::new("escape", ClearFilters, l),
        KeyBinding::new("escape", FocusList, Some(SEARCH_CONTEXT)),
        KeyBinding::new("escape", FocusList, Some(COMPOSER_CONTEXT)),
        KeyBinding::new(sec!("r"), Refresh, None),
        KeyBinding::new("q", Quit, l),
        KeyBinding::new(sec!("q"), Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

/// Cheap change detector for auto-refresh.
fn fingerprint(snap: &Snapshot) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for i in &snap.items {
        (&i.item_id, i.updated_at_us, &i.state, &i.labels).hash(&mut h);
    }
    let mut blockers: Vec<_> = snap.blocker_map.iter().collect();
    blockers.sort_unstable();
    blockers.hash(&mut h);
    let mut parents: Vec<_> = snap.parent_map.iter().collect();
    parents.sort_unstable();
    parents.hash(&mut h);
    snap.related.hash(&mut h);
    h.finish()
}

/// Runs a dialog's submit; shared by its OK button and Ctrl+Enter.
type SubmitFn = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

pub const SORTS: [SortField; 5] = [
    SortField::Execution,
    SortField::Priority,
    SortField::Created,
    SortField::Updated,
    SortField::Tags,
];

pub fn sort_title(sort: SortField) -> &'static str {
    match sort {
        SortField::Execution => "Execution order",
        SortField::Priority => "Priority",
        SortField::Created => "Newest",
        SortField::Updated => "Recently updated",
        SortField::Tags => "Label",
    }
}

/// Command-line choices applied once at startup.
#[derive(Debug, Clone, Default)]
pub struct StartOptions {
    pub show_done: bool,
    pub select: Option<String>,
    pub query: Option<String>,
    /// Debug hook (`BONES_UI_OPEN`): open a dialog at startup for screenshots.
    pub open: Option<String>,
    /// Skip loading the semantic model (`--no-semantic`).
    pub no_semantic: bool,
    pub appearance: Appearance,
}

/// Requests the [`crate::shell::Shell`] handles: switching projects.
#[derive(Debug, Clone)]
pub enum ProjectEvent {
    Open(std::path::PathBuf),
    Browse,
}

impl EventEmitter<ProjectEvent> for BonesApp {}

/// One visible list row: a model row plus tree info.
#[derive(Debug, Clone)]
pub struct ListRow {
    pub row: Row,
    pub has_children: bool,
}

pub struct BonesApp {
    ctx: Ctx,
    project_name: String,
    snapshot: Snapshot,
    snapshot_fp: u64,
    rows: Vec<ListRow>,
    collapsed: HashSet<String>,
    opts: ViewOptions,
    selected: Option<usize>,
    detail: Option<DetailItem>,
    list_focus: FocusHandle,
    list_scroll: UniformListScrollHandle,
    search_input: Entity<InputState>,
    /// Query to restore when the user presses Esc in the search box.
    search_prev: String,
    search_gen: u64,
    search_refining: bool,
    comment_input: Entity<TextareaState>,
    semantic_model: Option<Arc<SemanticModel>>,
    /// User's sidebar choice; `None` follows the window width.
    sidebar_open: Option<bool>,
    /// Whether the details pane is shown; remembered in [`Settings`].
    show_details: bool,
    /// Whether the sidebar lists every label or only the busiest.
    pub(super) show_all_labels: bool,
    /// Label tags in list rows; remembered in [`Settings`].
    show_labels: bool,
    /// Whether the sidebar is collapsed this frame (set in render).
    sidebar_collapsed_now: bool,
    /// Bones left by following links, for the details pane's back button.
    back: Vec<String>,
    forward: Vec<String>,
    compact_rows: bool,
    /// Whether the main pane shows the graph instead of the list;
    /// remembered in [`Settings`].
    graph_mode: bool,
    graph: graph::GraphView,
    status: Option<String>,
    _tasks: Vec<Task<()>>,
    _subs: Vec<Subscription>,
}

impl BonesApp {
    pub fn new(ctx: Ctx, start: StartOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let project_name = ctx
            .project_root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ctx.project_root.display().to_string());

        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search bones"));
        let comment_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 10)
                .placeholder("Leave a comment… (Markdown, Ctrl+Enter to send)")
        });

        let subs = vec![
            cx.subscribe_in(&search_input, window, Self::on_search_event),
            cx.subscribe_in(
                &comment_input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.submit_comment(false, window, cx),
                    // The Comment button enables once there is text.
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
        ];

        let list_focus = cx.focus_handle();
        list_focus.focus(window, cx);

        let mut this = Self {
            ctx,
            project_name,
            snapshot: Snapshot::default(),
            snapshot_fp: 0,
            rows: Vec::new(),
            collapsed: HashSet::new(),
            opts: ViewOptions::default(),
            selected: None,
            detail: None,
            list_focus,
            list_scroll: UniformListScrollHandle::new(),
            search_input,
            search_prev: String::new(),
            search_gen: 0,
            search_refining: false,
            comment_input,
            semantic_model: None,
            sidebar_open: Settings::get(cx).sidebar_open,
            show_details: Settings::get(cx).show_details,
            show_all_labels: false,
            show_labels: Settings::get(cx).show_labels,
            sidebar_collapsed_now: false,
            back: Vec::new(),
            forward: Vec::new(),
            compact_rows: false,
            graph_mode: Settings::get(cx).graph,
            graph: graph::GraphView::default(),
            status: None,
            _tasks: Vec::new(),
            _subs: subs,
        };
        if start.show_done {
            this.opts.view = View::All;
        }
        this.reload_now(cx);
        if let Some(q) = start.query {
            this.search_input
                .update(cx, |s, cx| s.set_value(q.clone(), window, cx));
            this.set_query(q, cx);
        }
        if let Some(id) = start.select {
            this.select_id(&id, true, cx);
        }
        this.start_refresh_loop(cx);
        if !start.no_semantic {
            this.load_semantic_model(cx);
        }
        if let Some(which) = start.open {
            // Defer until the window's Root exists.
            cx.defer_in(window, move |this, window, cx| match which.as_str() {
                "new" => this.open_bone_form(false, window, cx),
                "edit" => this.open_bone_form(true, window, cx),
                "close" => this.open_note(None, window, cx),
                "link" => this.open_link_picker(window, cx),
                "links" => this.open_links_editor(window, cx),
                "help" => this.open_help(window, cx),
                other => tracing::warn!("unknown BONES_UI_OPEN dialog {other}"),
            });
        }
        this
    }

    // -- data ---------------------------------------------------------------

    fn reload_now(&mut self, cx: &mut Context<Self>) {
        match Snapshot::load(&self.ctx.db_path) {
            Ok(snap) => {
                self.snapshot_fp = fingerprint(&snap);
                self.snapshot = snap;
                self.recompute(cx);
            }
            Err(e) => self.set_status(format!("Could not load bones: {e:#}"), cx),
        }
    }

    fn start_refresh_loop(&mut self, cx: &mut Context<Self>) {
        let db = self.ctx.db_path.clone();
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(REFRESH_EVERY).await;
                let db = db.clone();
                let loaded = cx
                    .background_spawn(async move { Snapshot::load(&db) })
                    .await;
                let Ok(snap) = loaded else { continue };
                let fp = fingerprint(&snap);
                let alive = this.update(cx, |this, cx| {
                    if fp != this.snapshot_fp {
                        this.snapshot_fp = fp;
                        this.snapshot = snap;
                        this.recompute(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        self._tasks.push(task);
    }

    fn load_semantic_model(&mut self, cx: &mut Context<Self>) {
        let root = self.ctx.project_root.clone();
        let task = cx.spawn(async move |this, cx| {
            let model = cx
                .background_spawn(async move { search::load_model(&root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.semantic_model = model;
                cx.notify();
            });
        });
        self._tasks.push(task);
    }

    /// Recompute visible rows, keeping the same bone selected when possible.
    fn recompute(&mut self, cx: &mut Context<Self>) {
        let keep = self.selected_id();
        let all = model::compute_rows(&self.snapshot, &self.opts);
        self.rows = collapse(&all, &self.collapsed);
        if self.graph_mode {
            self.relayout_graph(&all);
        }
        let pos = keep.and_then(|id| self.row_of(&id));
        self.selected = pos.or_else(|| self.first_bone_row());
        self.refresh_detail();
        cx.notify();
    }

    fn row_of(&self, id: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| matches!(&r.row, Row::Bone { item, .. } if item.item_id == id))
    }

    fn first_bone_row(&self) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| matches!(r.row, Row::Bone { .. }))
    }

    fn selected_id(&self) -> Option<String> {
        match &self.rows.get(self.selected?)?.row {
            Row::Bone { item, .. } => Some(item.item_id.clone()),
            Row::DoneDivider => None,
        }
    }

    fn refresh_detail(&mut self) {
        let id = self.selected_id();
        self.detail = id.and_then(|id| model::load_detail(&self.ctx.db_path, &id).ok());
    }

    fn select_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        if !matches!(self.rows.get(ix).map(|r| &r.row), Some(Row::Bone { .. })) {
            return;
        }
        self.selected = Some(ix);
        self.list_scroll.scroll_to_item(ix, ScrollStrategy::Center);
        self.refresh_detail();
        cx.notify();
    }

    /// Select bone `id`. With `reveal`, switch to the All view, clear filters
    /// and expand ancestors when they hide it, as when following a link.
    fn select_id(&mut self, id: &str, reveal: bool, cx: &mut Context<Self>) {
        if reveal && self.row_of(id).is_none() && self.snapshot.find(id).is_some() {
            let mut parent = self.snapshot.parent_map.get(id).cloned().flatten();
            while let Some(p) = parent {
                self.collapsed.remove(&p);
                parent = self.snapshot.parent_map.get(&p).cloned().flatten();
            }
            let all = model::compute_rows(&self.snapshot, &self.opts);
            self.rows = collapse(&all, &self.collapsed);
            if self.row_of(id).is_none() {
                self.opts.filter = FilterState::default();
                self.opts.search_ids = None;
                self.opts.view = View::All;
                let all = model::compute_rows(&self.snapshot, &self.opts);
                self.rows = collapse(&all, &self.collapsed);
                self.set_status("Showing all bones to reveal the linked one".into(), cx);
            }
        }
        if let Some(ix) = self.row_of(id) {
            self.select_row(ix, cx);
        }
    }

    /// Step the selection by `delta` bone rows, skipping the divider.
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let bones: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r.row, Row::Bone { .. }))
            .map(|(i, _)| i)
            .collect();
        if bones.is_empty() {
            return;
        }
        let cur = self
            .selected
            .and_then(|s| bones.iter().position(|b| *b == s))
            .unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, bones.len() as isize - 1) as usize;
        self.select_row(bones[next], cx);
    }

    fn toggle_collapsed(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.collapsed.remove(id) {
            self.collapsed.insert(id.to_string());
        }
        self.recompute(cx);
    }

    fn on_collapse(&mut self, _: &CollapseRow, _: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else { return };
        let Some(r) = self.rows.get(ix) else { return };
        let Row::Bone { item, depth } = &r.row else {
            return;
        };
        if r.has_children && !self.collapsed.contains(&item.item_id) {
            let id = item.item_id.clone();
            self.toggle_collapsed(&id, cx);
        } else if *depth > 0 {
            // Go to the parent row.
            let depth = *depth;
            if let Some(p) = (0..ix)
                .rev()
                .find(|&i| matches!(&self.rows[i].row, Row::Bone { depth: d, .. } if *d < depth))
            {
                self.select_row(p, cx);
            }
        }
    }

    fn on_expand(&mut self, _: &ExpandRow, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_id()
            && self.collapsed.contains(&id)
        {
            self.toggle_collapsed(&id, cx);
        }
    }

    fn set_status(&mut self, msg: String, cx: &mut Context<Self>) {
        self.status = Some(msg);
        cx.notify();
    }

    fn after_write(
        &mut self,
        msg: String,
        select: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reload_now(cx);
        if let Some(id) = select {
            self.select_id(&id, false, cx);
        }
        self.detail = self
            .selected_id()
            .and_then(|id| model::load_detail(&self.ctx.db_path, &id).ok());
        window.push_notification(Notification::success(msg.clone()), cx);
        self.set_status(msg, cx);
        self.list_focus.focus(window, cx);
    }

    fn report_error(&mut self, err: anyhow::Error, window: &mut Window, cx: &mut Context<Self>) {
        let msg = format!("{err:#}");
        window.push_notification(Notification::error(msg.clone()), cx);
        self.set_status(msg, cx);
    }

    // -- inline edits (inspector dropdowns, context menus) -------------------

    /// Move `id` to `target`, reopening first when it is closed.
    pub(crate) fn set_state(
        &mut self,
        id: &str,
        target: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.snapshot.find(id).map(|i| i.state.clone()) else {
            return;
        };
        let (root, db, agent) = (&self.ctx.project_root, &self.ctx.db_path, &self.ctx.agent);
        let result = (|| -> anyhow::Result<()> {
            if model::is_closed(&current) && matches!(target, State::Open | State::Doing) {
                actions::move_item_state(root, db, agent, id, State::Open, None, true)?;
                if target == State::Doing {
                    actions::do_item(root, db, agent, id)?;
                }
            } else {
                actions::move_item_state(root, db, agent, id, target, None, false)?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => self.after_write(
                format!("{id} → {}", icons::status_label(&target.to_string())),
                Some(id.to_string()),
                window,
                cx,
            ),
            Err(e) => self.report_error(e, window, cx),
        }
    }

    pub(crate) fn set_field(
        &mut self,
        id: &str,
        field: &str,
        value: serde_json::Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let updates = [(field.to_string(), value)];
        match actions::update_item_fields(
            &self.ctx.project_root,
            &self.ctx.db_path,
            &self.ctx.agent,
            id,
            &updates,
        ) {
            Ok(()) => self.after_write(
                format!("Updated {field} of {id}"),
                Some(id.to_string()),
                window,
                cx,
            ),
            Err(e) => self.report_error(e, window, cx),
        }
    }

    /// Send the inline comment; with `close`, also close (or reopen) the bone.
    fn submit_comment(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else {
            return;
        };
        let body = self.comment_input.read(cx).value().trim().to_string();
        if body.is_empty() && !close {
            return;
        }
        let (root, db, agent) = (&self.ctx.project_root, &self.ctx.db_path, &self.ctx.agent);
        let id = detail.id.clone();
        let result = (|| -> anyhow::Result<String> {
            if !body.is_empty() {
                actions::add_comment(root, db, agent, &id, &body)?;
            }
            if !close {
                return Ok(format!("Commented on {id}"));
            }
            let reason = (!body.is_empty()).then(|| body.clone());
            if model::is_closed(&detail.state) {
                actions::move_item_state(root, db, agent, &id, State::Open, reason, true)?;
                Ok(format!("Reopened {id}"))
            } else {
                actions::move_item_state(root, db, agent, &id, State::Done, reason, false)?;
                Ok(format!("Closed {id}"))
            }
        })();
        match result {
            Ok(msg) => {
                self.comment_input
                    .update(cx, |s, cx| s.set_value("", window, cx));
                self.after_write(msg, Some(id), window, cx);
            }
            Err(e) => self.report_error(e, window, cx),
        }
    }

    // -- search and filters -------------------------------------------------

    fn on_search_event(
        &mut self,
        input: &Entity<InputState>,
        ev: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            InputEvent::Change => {
                let q = input.read(cx).value().to_string();
                self.set_query(q, cx);
            }
            InputEvent::PressEnter { .. } => {
                self.search_prev = self.opts.filter.search_query.clone();
                self.list_focus.focus(window, cx);
            }
            InputEvent::Focus => self.search_prev = self.opts.filter.search_query.clone(),
            InputEvent::Blur => {}
        }
    }

    fn set_query(&mut self, q: String, cx: &mut Context<Self>) {
        if q.trim() == self.opts.filter.search_query.trim() {
            self.opts.filter.search_query = q;
            return;
        }
        self.opts.filter.search_query = q.clone();
        self.search_gen += 1;
        let generation = self.search_gen;
        if q.trim().is_empty() {
            self.opts.search_ids = None;
            self.search_refining = false;
            self.recompute(cx);
            return;
        }
        // Tier 1 runs inline: it is fast and avoids a flash of stale rows.
        self.opts.search_ids = search::fast(&self.ctx.db_path, &q);
        self.recompute(cx);

        let Some(model) = self.semantic_model.clone() else {
            return;
        };
        self.search_refining = true;
        let db = self.ctx.db_path.clone();
        let task = cx.spawn(async move |this, cx| {
            let ids = cx
                .background_spawn(async move { search::semantic(&db, &model, &q) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.search_gen != generation {
                    return;
                }
                this.search_refining = false;
                if let Some(ids) = ids {
                    this.opts.search_ids = Some(ids);
                }
                this.recompute(cx);
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
    }

    pub(crate) fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.opts.view = view;
        self.recompute(cx);
    }

    /// Toggle a sidebar filter: clicking the active one clears it.
    pub(crate) fn toggle_filter(
        &mut self,
        pick: fn(&mut FilterState) -> &mut Option<String>,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        let slot = pick(&mut self.opts.filter);
        *slot = if slot.as_deref() == Some(value) {
            None
        } else {
            Some(value.to_string())
        };
        self.recompute(cx);
    }

    pub(crate) fn set_sort(&mut self, sort: SortField, cx: &mut Context<Self>) {
        self.opts.sort = sort;
        self.recompute(cx);
    }

    fn has_filters(&self) -> bool {
        let f = &self.opts.filter;
        f.kind.is_some() || f.urgency.is_some() || f.label.is_some() || f.state.is_some()
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opts.filter = FilterState::default();
        self.opts.search_ids = None;
        self.search_prev.clear();
        self.search_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.recompute(cx);
    }

    // -- actions ------------------------------------------------------------

    fn on_focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.update(cx, |s, cx| s.focus(window, cx));
    }

    fn on_focus_list(&mut self, _: &FocusList, window: &mut Window, cx: &mut Context<Self>) {
        // Esc in the search box restores the query from before it was focused.
        if self
            .search_input
            .focus_handle(cx)
            .contains_focused(window, cx)
        {
            let prev = self.search_prev.clone();
            self.search_input
                .update(cx, |s, cx| s.set_value(prev.clone(), window, cx));
            self.set_query(prev, cx);
        }
        self.list_focus.focus(window, cx);
    }

    pub fn project_root(&self) -> &std::path::Path {
        &self.ctx.project_root
    }

    pub(crate) fn set_show_details(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.show_details != show {
            self.show_details = show;
            Settings::update(cx, |s| s.show_details = show);
            cx.notify();
        }
    }

    fn on_clear_filters(&mut self, _: &ClearFilters, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_filters() && self.opts.filter.search_query.is_empty() {
            // Nothing to clear: Esc hides the details instead.
            self.set_show_details(false, cx);
            return;
        }
        self.clear_filters(window, cx);
        self.set_status("Filters cleared".into(), cx);
    }

    fn on_cycle_sort(&mut self, _: &CycleSort, _: &mut Window, cx: &mut Context<Self>) {
        self.set_sort(self.opts.sort.next(), cx);
        self.set_status(format!("Sort: {}", sort_title(self.opts.sort)), cx);
    }

    fn toggle_done(&mut self, cx: &mut Context<Self>) {
        let view = if self.opts.view == View::All {
            View::Active
        } else {
            View::All
        };
        self.set_view(view, cx);
        self.set_status(format!("View: {}", view.label()), cx);
    }

    fn on_copy_id(&mut self, _: &CopyId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_id() {
            self.copy_id(&id, window, cx);
        }
    }

    pub(crate) fn copy_id(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(id.to_string()));
        window.push_notification(Notification::info(format!("Copied {id}")), cx);
    }

    fn on_start(&mut self, _: &StartBone, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_id() {
            self.set_state(&id, State::Doing, window, cx);
        }
    }

    fn on_add_comment(&mut self, _: &AddComment, window: &mut Window, cx: &mut Context<Self>) {
        if self.detail.is_some() {
            self.set_show_details(true, cx);
            self.comment_input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    // -- dialogs ------------------------------------------------------------

    pub(crate) fn open_bone_form(
        &mut self,
        edit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let detail = if edit {
            match self.detail.clone() {
                Some(d) => Some(d),
                None => return,
            }
        } else {
            None
        };
        let form = cx.new(|cx| BoneForm::new(detail.as_ref(), window, cx));
        let title = match &detail {
            Some(d) => format!("Edit {}", d.id),
            None => "New bone".to_string(),
        };
        let ok = if edit { "Save changes" } else { "Create bone" };
        let focus = form.read(cx).title.focus_handle(cx);
        self.open_form(
            form,
            title,
            ok,
            focus,
            theme::zpx(640., cx),
            window,
            cx,
            |f, ctx, cx| {
                let editing = f.edit_id.is_some();
                f.submit(ctx, cx).map(|id| {
                    let msg = if editing {
                        format!("Updated {id}")
                    } else {
                        format!("Created {id}")
                    };
                    (msg, Some(id))
                })
            },
        );
    }

    pub(crate) fn open_note(
        &mut self,
        mode: Option<NoteMode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(detail) = self.detail.clone() else {
            return;
        };
        let Some(mode) = mode.or_else(|| NoteMode::toggle_for(&detail.state)) else {
            return;
        };
        let form = cx.new(|cx| NoteForm::new(detail.id.clone(), mode, window, cx));
        let focus = form.read(cx).body.focus_handle(cx);
        let id = detail.id.clone();
        self.open_form(
            form,
            mode.title(&id),
            mode.ok_label(),
            focus,
            theme::zpx(520., cx),
            window,
            cx,
            move |f, ctx, cx| f.submit(ctx, cx).map(|msg| (msg, Some(id.clone()))),
        );
    }

    pub(crate) fn open_link_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else {
            return;
        };
        let snap = self.snapshot.clone();
        let form = cx.new(|cx| LinkPicker::new(detail.id.clone(), &snap, window, cx));
        let focus = form.read(cx).query.focus_handle(cx);
        let id = detail.id.clone();
        self.open_form(
            form,
            format!("Link {id} to…"),
            "Add link",
            focus,
            theme::zpx(620., cx),
            window,
            cx,
            move |f, ctx, cx| f.submit(ctx, cx).map(|msg| (msg, Some(id.clone()))),
        );
    }

    pub(crate) fn open_links_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.clone() else {
            return;
        };
        let links = match model::load_links(&self.ctx.db_path, &detail) {
            Ok(l) => l,
            Err(e) => return self.report_error(e, window, cx),
        };
        if links.is_empty() {
            window.push_notification(Notification::info("This bone has no links yet"), cx);
            return;
        }
        let id = detail.id.clone();
        let form = cx.new(|_| LinkEditor::new(id.clone(), links));
        let focus = cx.focus_handle();
        self.open_form(
            form,
            format!("Links of {id}"),
            "Apply",
            focus,
            theme::zpx(720., cx),
            window,
            cx,
            move |f, ctx, cx| f.submit(ctx, cx).map(|msg| (msg, Some(id.clone()))),
        );
    }

    /// Open `form` in a dialog with Cancel / OK buttons. `submit` runs on OK
    /// or Ctrl+Enter; on success the dialog closes and the list reloads, on
    /// failure the error shows inside the form.
    #[allow(clippy::too_many_arguments)]
    fn open_form<F>(
        &mut self,
        form: Entity<F>,
        title: String,
        ok_label: &'static str,
        initial_focus: FocusHandle,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
        submit: impl Fn(&mut F, &Ctx, &mut Context<F>) -> anyhow::Result<(String, Option<String>)>
        + 'static,
    ) where
        F: Render + EventEmitter<SubmitRequested> + HasError,
    {
        let app = cx.entity().downgrade();
        let submit = std::rc::Rc::new(submit);
        let run: SubmitFn = {
            let form = form.clone();
            let app = app.clone();
            let ctx = self.ctx.clone();
            std::rc::Rc::new(move |window: &mut Window, cx: &mut App| {
                let result = form.update(cx, |f, cx| {
                    let r = submit(f, &ctx, cx);
                    if let Err(e) = &r {
                        f.set_error(format!("{e:#}"));
                        cx.notify();
                    }
                    r
                });
                if let Ok((msg, select)) = result {
                    window.close_dialog(cx);
                    let _ = app.update(cx, |app, cx| app.after_write(msg, select, window, cx));
                }
            })
        };

        let sub = {
            let run = run.clone();
            // The event arrives while this view is being updated; `run` updates
            // it again, so defer to the next turn of the event loop.
            cx.subscribe_in(
                &form,
                window,
                move |_, _, _: &SubmitRequested, window, cx| {
                    let run = run.clone();
                    window.defer(cx, move |window, cx| run(window, cx));
                },
            )
        };
        self._subs.push(sub);

        let first = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                initial_focus.focus(window, cx);
            }
            let ok = run.clone();
            let app = app.clone();
            dialog
                .title(title.clone())
                .w(width)
                .on_close(move |_, window, cx| {
                    let _ = app.update(cx, |app, cx| app.list_focus.focus(window, cx));
                })
                .child(form.clone())
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .label("Cancel")
                                .ghost()
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("ok")
                                .label(ok_label)
                                .primary()
                                .on_click(move |_, window, cx| ok(window, cx)),
                        ),
                )
        });
    }

    pub(crate) fn open_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let app = app.clone();
            dialog
                .title("Keyboard shortcuts")
                .w(theme::zpx(760., cx))
                .on_close(move |_, window, cx| {
                    let _ = app.update(cx, |app, cx| app.list_focus.focus(window, cx));
                })
                .child({
                    // Two columns: Navigate | Act + View, so nothing is cut off.
                    let section = |(title, keys): &(
                        &'static str,
                        &'static [(&'static str, &'static str)],
                    )| {
                        v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(theme.muted_foreground)
                                    .pb_1()
                                    .child(title.to_string()),
                            )
                            .children(keys.iter().map(|(k, what)| {
                                h_flex()
                                    .gap_3()
                                    .py_0p5()
                                    .child(div().flex_1().min_w_0().text_sm().child(*what))
                                    .child(div().flex_none().child(Kbd::label(*k)))
                            }))
                    };
                    h_flex()
                        .gap_8()
                        .items_start()
                        .child(div().flex_1().min_w_0().child(section(&HOTKEYS[0])))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_4()
                                .children(HOTKEYS[1..].iter().map(section)),
                        )
                })
        });
    }

    /// Below this window width the sidebar starts collapsed to icons.
    const SIDEBAR_BREAKPOINT: f32 = 1100.;

    fn sidebar_collapsed(&self, window: &Window, cx: &App) -> bool {
        let auto = window.viewport_size().width >= theme::zpx(Self::SIDEBAR_BREAKPOINT, cx);
        !self.sidebar_open.unwrap_or(auto)
    }

    pub(crate) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.sidebar_collapsed(window, cx);
        self.sidebar_open = Some(open);
        Settings::update(cx, |s| s.sidebar_open = Some(open));
        cx.notify();
    }

    pub(crate) fn toggle_labels(&mut self, cx: &mut Context<Self>) {
        self.show_labels = !self.show_labels;
        let show = self.show_labels;
        Settings::update(cx, |s| s.show_labels = show);
        cx.notify();
    }

    /// Follow a link to bone `id`, remembering where we came from.
    pub(crate) fn navigate_to(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(cur) = self.selected_id() {
            if cur == id {
                return;
            }
            self.back.push(cur);
        }
        self.forward.clear();
        self.select_id(id, true, cx);
    }

    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        self.step_history(true, cx);
    }

    pub(crate) fn go_forward(&mut self, cx: &mut Context<Self>) {
        self.step_history(false, cx);
    }

    fn step_history(&mut self, back: bool, cx: &mut Context<Self>) {
        let cur = self.selected_id();
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        // Skip bones that no longer exist.
        while let Some(id) = from.pop() {
            if self.snapshot.find(&id).is_none() {
                continue;
            }
            to.extend(cur);
            self.select_id(&id, true, cx);
            return;
        }
    }

    pub(crate) fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub(crate) fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub(crate) fn toggle_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        theme::toggle(window, cx);
        cx.notify();
    }

    fn render_status(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let shown = self
            .rows
            .iter()
            .filter(|r| matches!(r.row, Row::Bone { .. }))
            .count();
        h_flex()
            .h(theme::u(26.))
            .px_3()
            .gap_4()
            .flex_none()
            .text_xs()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.status_bar)
            .text_color(theme.muted_foreground)
            .child(format!("{shown} shown"))
            .child(format!("{} total", self.snapshot.items.len()))
            .when(self.search_refining, |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .child(Icon::new(IconName::LoaderCircle).xsmall())
                        .child("Refining search…"),
                )
            })
            .child(div().flex_1().truncate().children(self.status.clone()))
            .child(if self.semantic_model.is_some() {
                "Semantic search on"
            } else {
                "Lexical search"
            })
    }
}

/// Hide the descendants of collapsed rows and mark rows that have children.
fn collapse(rows: &[Row], collapsed: &HashSet<String>) -> Vec<ListRow> {
    let depth_of = |r: &Row| match r {
        Row::Bone { depth, .. } => Some(*depth),
        Row::DoneDivider => None,
    };
    let mut out = Vec::with_capacity(rows.len());
    let mut hide_below: Option<usize> = None;
    for (i, row) in rows.iter().enumerate() {
        let depth = depth_of(row);
        if let (Some(limit), Some(d)) = (hide_below, depth)
            && d > limit
        {
            continue;
        }
        hide_below = None;
        let has_children = match (depth, rows.get(i + 1).and_then(depth_of)) {
            (Some(d), Some(next)) => next > d,
            _ => false,
        };
        if let Row::Bone { item, depth } = row
            && has_children
            && collapsed.contains(&item.item_id)
        {
            hide_below = Some(*depth);
        }
        out.push(ListRow {
            row: row.clone(),
            has_children,
        });
    }
    out
}

/// Forms that can show an error under their fields.
pub trait HasError {
    fn set_error(&mut self, msg: String);
}

macro_rules! has_error {
    ($($t:ty),*) => { $(impl HasError for $t { fn set_error(&mut self, msg: String) { self.error = Some(msg); } })* };
}
has_error!(BoneForm, NoteForm, LinkPicker, LinkEditor);

impl Render for BonesApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let inspector = self.render_inspector(window, cx);
        let collapsed = self.sidebar_collapsed(window, cx);
        self.sidebar_collapsed_now = collapsed;
        // Widths below are in pixels at 100% zoom.
        let z = theme::zoom(cx);
        let sidebar_w = if collapsed { 48. } else { 255. * z };
        let main_w = (f32::from(window.viewport_size().width) - sidebar_w) / z;
        let list_w = (main_w * 0.48).clamp(340., 760.);
        // Label tags need room; drop them from rows in a narrow list.
        self.compact_rows = !self.show_labels || (self.show_details && list_w < 520.);
        let body = if self.show_details {
            h_resizable("main")
                .child(
                    resizable_panel()
                        .size(px(list_w * z))
                        .size_range(px(300. * z)..px(1400. * z))
                        .child(self.render_list(window, cx)),
                )
                .child(
                    resizable_panel().size_range(px(320. * z)..px(4000.)).child(
                        div()
                            .size_full()
                            .border_l_1()
                            .border_color(theme.border)
                            .child(inspector),
                    ),
                )
                .into_any_element()
        } else {
            self.render_list(window, cx).into_any_element()
        };
        h_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.reload_now(cx);
                this.set_status("Reloaded".into(), cx);
            }))
            .on_action(cx.listener(|this, _: &NewBone, w, cx| this.open_bone_form(false, w, cx)))
            .on_action(cx.listener(Self::on_focus_search))
            .on_action(
                cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)),
            )
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go_back(cx)))
            .on_action(cx.listener(|this, _: &GoForward, _, cx| this.go_forward(cx)))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.go_back(cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.go_forward(cx)),
            )
            .child(self.render_sidebar(collapsed, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(div().flex_1().min_h_0().child(body))
                    .child(self.render_status(cx)),
            )
    }
}

#[cfg(test)]
impl BonesApp {
    pub(crate) fn test_selected_id(&self) -> Option<String> {
        self.selected_id()
    }
    pub(crate) fn test_detail(&self) -> Option<&DetailItem> {
        self.detail.as_ref()
    }
    pub(crate) fn test_query(&self) -> String {
        self.opts.filter.search_query.clone()
    }
    pub(crate) fn test_graph_mode(&self) -> bool {
        self.graph_mode
    }
    pub(crate) fn test_graph(&self) -> &crate::graph::GraphLayout {
        &self.graph.layout
    }
    pub(crate) fn test_show_details(&self) -> bool {
        self.show_details
    }
    pub(crate) fn test_select(&mut self, id: &str, cx: &mut Context<Self>) {
        self.select_id(id, false, cx);
    }
    pub(crate) fn test_visible_ids(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|r| match &r.row {
                Row::Bone { item, .. } => Some(item.item_id.clone()),
                Row::DoneDivider => None,
            })
            .collect()
    }
}
