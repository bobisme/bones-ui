//! Headless UI tests: real key presses and text input against `BonesApp`,
//! checked against what lands in the bones projection.

use crate::actions::{self, Ctx};
use crate::app::{self, BonesApp, StartOptions};
use bones_core::db::{migrations, project::ensure_tracking_table, query};
use bones_core::shard::ShardManager;
use gpui_kit::component::Root;
use gpui_kit::test::{TestAppContextExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, Entity, TestAppContext, WindowHandle, px, size};
use std::time::Duration;

fn setup_project() -> (tempfile::TempDir, Ctx) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let bones = root.join(".bones");
    std::fs::create_dir_all(bones.join("events")).unwrap();
    let db_path = bones.join("bones.db");
    let mut conn = rusqlite::Connection::open(&db_path).unwrap();
    migrations::migrate(&mut conn).unwrap();
    ensure_tracking_table(&conn).unwrap();
    ShardManager::new(&bones).init().unwrap();
    let ctx = Ctx {
        project_root: root,
        db_path,
        agent: "ui-test".into(),
    };
    (dir, ctx)
}

fn create(ctx: &Ctx, title: &str) -> String {
    actions::create_task(&ctx.project_root, &ctx.db_path, &ctx.agent, title).unwrap()
}

fn open_app(cx: &mut TestAppContext, ctx: Ctx) -> (WindowHandle<Root>, Entity<BonesApp>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
        app::bind_keys(cx);
    });
    let mut content = None;
    let handle = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let start = StartOptions {
            no_semantic: true,
            ..Default::default()
        };
        let view = cx.new(|cx| BonesApp::new(ctx, start, window, cx));
        content = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = content.unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.render_frame(cx))
        .unwrap();
    (handle, view)
}

fn press(cx: &mut TestAppContext, h: WindowHandle<Root>, keys: &[&str]) {
    for k in keys {
        cx.update_window(h.into(), |_, window, cx| window.press(k, cx))
            .unwrap();
        cx.run_until_parked();
    }
}

fn type_text(cx: &mut TestAppContext, h: WindowHandle<Root>, text: &str) {
    cx.update_window(h.into(), |_, window, cx| window.input(text, cx))
        .unwrap();
    cx.run_until_parked();
}

async fn wait_dialog(cx: &mut TestAppContext, h: WindowHandle<Root>, open: bool) {
    cx.wait_for(h.into(), Duration::from_secs(2), move |window, _| {
        window.try_find("dialog").is_some() == open
    })
    .await;
}

#[gpui_kit::test]
async fn keyboard_navigation_moves_selection(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let a = create(&ctx, "Alpha");
    let b = create(&ctx, "Bravo");
    let (h, view) = open_app(cx, ctx);

    let first = view.read_with(cx, |v, _| v.test_selected_id()).unwrap();
    press(cx, h, &["j"]);
    let second = view.read_with(cx, |v, _| v.test_selected_id()).unwrap();
    assert_ne!(first, second, "j moves to the next bone");
    let mut both = vec![first.clone(), second];
    both.sort();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(both, want);
    press(cx, h, &["k"]);
    assert_eq!(view.read_with(cx, |v, _| v.test_selected_id()), Some(first));
}

#[gpui_kit::test]
async fn graph_view_shows_linked_bones(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let a = create(&ctx, "Blocker");
    let b = create(&ctx, "Blocked");
    let c = create(&ctx, "Related");
    let lone = create(&ctx, "On its own");
    let (root, db, agent) = (&ctx.project_root, &ctx.db_path, &ctx.agent);
    actions::add_link(root, db, agent, &b, &a, "blocks").unwrap();
    actions::add_link(root, db, agent, &b, &c, "related_to").unwrap();
    let (h, view) = open_app(cx, ctx);

    press(cx, h, &["v"]);
    let (on, mut ids, unlinked, edges) = view.read_with(cx, |v, _| {
        let g = v.test_graph();
        let ids: Vec<String> = g.nodes.iter().map(|n| n.id.clone()).collect();
        (v.test_graph_mode(), ids, g.unlinked, g.edges.len())
    });
    assert!(on, "v switches to the graph");
    ids.sort();
    let mut want = vec![a.clone(), b.clone(), c];
    want.sort();
    assert_eq!(ids, want, "linked bones only");
    assert!(!ids.contains(&lone));
    assert_eq!(unlinked, 1);
    assert_eq!(edges, 2);
    let (ax, bx) = view.read_with(cx, |v, _| {
        let g = v.test_graph();
        let x = |id: &str| g.nodes[g.index_of(id).unwrap()].x;
        (x(&a), x(&b))
    });
    assert!(ax < bx, "the blocker is left of what it blocks");

    // The graph renders, list keys still move the selection, f fits.
    cx.update_window(h.into(), |_, window, cx| window.render_frame(cx))
        .unwrap();
    let before = view.read_with(cx, |v, _| v.test_selected_id());
    press(cx, h, &["j", "f"]);
    assert_ne!(view.read_with(cx, |v, _| v.test_selected_id()), before);

    press(cx, h, &["v"]);
    assert!(!view.read_with(cx, |v, _| v.test_graph_mode()));
}

#[gpui_kit::test]
async fn create_comment_and_close(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    create(&ctx, "Existing bone");
    let db = ctx.db_path.clone();
    let (h, view) = open_app(cx, ctx);

    // a → new bone dialog with the title focused; Ctrl+Enter submits.
    press(cx, h, &["a"]);
    wait_dialog(cx, h, true).await;
    type_text(cx, h, "Built from the GUI");
    press(cx, h, &["ctrl-enter"]);
    wait_dialog(cx, h, false).await;

    let id = view
        .read_with(cx, |v, _| v.test_selected_id())
        .expect("new bone selected");
    let conn = query::try_open_projection(&db).unwrap().unwrap();
    let item = query::get_item(&conn, &id, false).unwrap().unwrap();
    assert_eq!(item.title, "Built from the GUI");

    // c → focus the inline comment box; Ctrl+Enter sends.
    press(cx, h, &["c"]);
    type_text(cx, h, "first comment");
    press(cx, h, &["ctrl-enter"]);
    cx.run_until_parked();
    let comments = query::get_comments(&conn, &id, None, None).unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].body, "first comment");
    assert_eq!(
        view.read_with(cx, |v, _| v.test_detail().map(|d| d.comments.len())),
        Some(1),
        "detail pane reloads after the write"
    );

    // x → close with a reason.
    press(cx, h, &["x"]);
    wait_dialog(cx, h, true).await;
    type_text(cx, h, "shipped");
    press(cx, h, &["ctrl-enter"]);
    wait_dialog(cx, h, false).await;
    let item = query::get_item(&conn, &id, false).unwrap().unwrap();
    assert_eq!(item.state, "done");

    // Closed bones are hidden until D shows them.
    assert!(
        !view
            .read_with(cx, |v, _| v.test_visible_ids())
            .contains(&id)
    );
    press(cx, h, &["shift-d"]);
    assert!(
        view.read_with(cx, |v, _| v.test_visible_ids())
            .contains(&id)
    );
}

#[gpui_kit::test]
async fn empty_title_keeps_dialog_open(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let (h, view) = open_app(cx, ctx);
    press(cx, h, &["a"]);
    wait_dialog(cx, h, true).await;
    press(cx, h, &["ctrl-enter"]);
    cx.run_until_parked();
    cx.update_window(h.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("dialog").is_some(),
            "validation keeps it open"
        );
    })
    .unwrap();
    assert!(view.read_with(cx, |v, _| v.test_visible_ids()).is_empty());
}

#[gpui_kit::test]
async fn slash_search_filters_and_escape_clears(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let wanted = create(&ctx, "Zebra crossing");
    create(&ctx, "Unrelated work");
    let (h, view) = open_app(cx, ctx);

    press(cx, h, &["/"]);
    type_text(cx, h, "zebra");
    assert_eq!(
        view.read_with(cx, |v, _| v.test_visible_ids()),
        vec![wanted]
    );
    // Enter returns to the list keeping the query; Esc on the list clears it.
    press(cx, h, &["enter", "escape"]);
    assert_eq!(view.read_with(cx, |v, _| v.test_visible_ids()).len(), 2);
}

#[gpui_kit::test]
async fn link_picker_adds_a_blocker(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let a = create(&ctx, "Needs the other");
    let b = create(&ctx, "Prerequisite");
    let db = ctx.db_path.clone();
    let (h, view) = open_app(cx, ctx);

    // Select `a`, then L → picker (default relation: Blocked by), search `b`.
    while view.read_with(cx, |v, _| v.test_selected_id()) != Some(a.clone()) {
        press(cx, h, &["j"]);
    }
    press(cx, h, &["shift-l"]);
    wait_dialog(cx, h, true).await;
    type_text(cx, h, &b);
    press(cx, h, &["enter"]);
    wait_dialog(cx, h, false).await;

    let conn = query::try_open_projection(&db).unwrap().unwrap();
    let deps = query::get_dependencies(&conn, &a).unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].depends_on_item_id, b);
    let blockers = view.read_with(cx, |v, _| {
        v.test_detail()
            .map(|d| d.blockers.iter().map(|r| r.id.clone()).collect::<Vec<_>>())
    });
    assert_eq!(blockers, Some(vec![b]));
}

#[gpui_kit::test]
async fn edit_dialog_renames_the_bone(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let id = create(&ctx, "Old name");
    let db = ctx.db_path.clone();
    let (h, _view) = open_app(cx, ctx);

    press(cx, h, &["e"]);
    wait_dialog(cx, h, true).await;
    press(cx, h, &["ctrl-a"]);
    type_text(cx, h, "New name");
    press(cx, h, &["ctrl-enter"]);
    wait_dialog(cx, h, false).await;

    let conn = query::try_open_projection(&db).unwrap().unwrap();
    assert_eq!(
        query::get_item(&conn, &id, false).unwrap().unwrap().title,
        "New name"
    );
}

#[gpui_kit::test]
async fn link_editor_removes_and_flips_links(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let a = create(&ctx, "Current");
    let b = create(&ctx, "Blocker");
    let p = create(&ctx, "Parent");
    actions::add_link(
        &ctx.project_root,
        &ctx.db_path,
        &ctx.agent,
        &a,
        &b,
        "blocks",
    )
    .unwrap();
    actions::set_parent(&ctx.project_root, &ctx.db_path, &ctx.agent, &a, &p).unwrap();
    let db = ctx.db_path.clone();
    let (h, view) = open_app(cx, ctx);

    while view.read_with(cx, |v, _| v.test_selected_id()) != Some(a.clone()) {
        press(cx, h, &["j"]);
    }
    press(cx, h, &["shift-e"]);
    wait_dialog(cx, h, true).await;
    // Links are listed dependencies first, then the parent: remove the
    // blocker (row 0) and leave the parent link (row 1) alone.
    cx.update_window(h.into(), |_, window, cx| {
        window.within("dialog").click("link-del-0", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(h.into(), |_, window, cx| {
        window.render_frame(cx);
        window.within("dialog").click("ok", cx);
    })
    .unwrap();
    wait_dialog(cx, h, false).await;

    let conn = query::try_open_projection(&db).unwrap().unwrap();
    assert!(
        query::get_dependencies(&conn, &a).unwrap().is_empty(),
        "blocker removed"
    );
    assert_eq!(
        query::get_item(&conn, &a, false)
            .unwrap()
            .unwrap()
            .parent_id,
        Some(p),
        "untouched parent link stays"
    );
}

#[test]
fn rows_nest_children_under_parents_and_split_done() {
    use crate::model::{Row, Snapshot, ViewOptions, compute_rows};
    let (_dir, ctx) = setup_project();
    let parent = create(&ctx, "Parent goal");
    let child = create(&ctx, "Child task");
    let done = create(&ctx, "Finished");
    actions::set_parent(&ctx.project_root, &ctx.db_path, &ctx.agent, &child, &parent).unwrap();
    actions::done_item(&ctx.project_root, &ctx.db_path, &ctx.agent, &done).unwrap();

    let snap = Snapshot::load(&ctx.db_path).unwrap();
    let hidden = compute_rows(&snap, &ViewOptions::default());
    let shape: Vec<(String, usize)> = hidden
        .iter()
        .filter_map(|r| match r {
            Row::Bone { item, depth } => Some((item.item_id.clone(), *depth)),
            Row::DoneDivider => None,
        })
        .collect();
    assert_eq!(shape, vec![(parent, 0), (child, 1)]);

    let shown = compute_rows(
        &snap,
        &ViewOptions {
            view: crate::model::View::All,
            ..Default::default()
        },
    );
    assert!(matches!(shown[2], Row::DoneDivider));
    assert!(matches!(&shown[3], Row::Bone { item, .. } if item.item_id == done));
}

#[gpui_kit::test]
async fn views_collapse_and_inline_status(cx: &mut TestAppContext) {
    use crate::model::View;
    let (_dir, ctx) = setup_project();
    let parent = create(&ctx, "Parent");
    let child = create(&ctx, "Child");
    let blocker = create(&ctx, "Blocker");
    actions::set_parent(&ctx.project_root, &ctx.db_path, &ctx.agent, &child, &parent).unwrap();
    actions::add_relationship(&ctx, crate::model::RelType::BlockedBy, &parent, &blocker).unwrap();
    let db = ctx.db_path.clone();
    let (h, view) = open_app(cx, ctx);

    // The Blocked view shows only the bone waiting on an open blocker.
    view.update(cx, |v, cx| v.set_view(View::Blocked, cx));
    assert_eq!(
        view.read_with(cx, |v, _| v.test_visible_ids()),
        vec![parent.clone()]
    );
    view.update(cx, |v, cx| v.set_view(View::Ready, cx));
    let ready = view.read_with(cx, |v, _| v.test_visible_ids());
    assert!(!ready.contains(&parent) && ready.contains(&blocker));

    // Collapse the parent with h / left; its child disappears, l brings it back.
    view.update(cx, |v, cx| v.set_view(View::Active, cx));
    view.update(cx, |v, cx| v.test_select(&parent, cx));
    press(cx, h, &["h"]);
    assert!(
        !view
            .read_with(cx, |v, _| v.test_visible_ids())
            .contains(&child)
    );
    press(cx, h, &["l"]);
    assert!(
        view.read_with(cx, |v, _| v.test_visible_ids())
            .contains(&child)
    );

    // Closing the blocker from the inspector's status menu unblocks the parent.
    cx.update_window(h.into(), |_, window, cx| {
        view.update(cx, |v, cx| {
            v.set_state(&blocker, bones_core::model::item::State::Done, window, cx)
        })
    })
    .unwrap();
    cx.run_until_parked();
    let conn = query::try_open_projection(&db).unwrap().unwrap();
    assert_eq!(
        query::get_item(&conn, &blocker, false)
            .unwrap()
            .unwrap()
            .state,
        "done"
    );
    view.update(cx, |v, cx| v.set_view(View::Blocked, cx));
    assert!(view.read_with(cx, |v, _| v.test_visible_ids()).is_empty());

    // Reopening to "doing" goes through open first.
    cx.update_window(h.into(), |_, window, cx| {
        view.update(cx, |v, cx| {
            v.set_state(&blocker, bones_core::model::item::State::Doing, window, cx)
        })
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        query::get_item(&conn, &blocker, false)
            .unwrap()
            .unwrap()
            .state,
        "doing"
    );
}

fn click_in(
    cx: &mut TestAppContext,
    h: WindowHandle<Root>,
    scope: Option<&'static str>,
    id: gpui_kit::ElementId,
    right: bool,
) {
    cx.update_window(h.into(), |_, window, cx| {
        window.render_frame(cx);
        match (scope, right) {
            (Some(s), false) => window.within(s).click(id, cx),
            (Some(s), true) => window.within(s).right_click(id, cx),
            (None, false) => window.click(id, cx),
            (None, true) => window.right_click(id, cx),
        }
    })
    .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn context_menu_and_status_dropdown_write(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let id = create(&ctx, "Menu target");
    let db = ctx.db_path.clone();
    let (h, _view) = open_app(cx, ctx);
    let conn = query::try_open_projection(&db).unwrap().unwrap();
    let state = || query::get_item(&conn, &id, false).unwrap().unwrap().state;

    // Right-click the row: Edit, Comment, ─, Start, Close…, Archive, …
    press(cx, h, &["shift-f10"]);
    click_in(cx, h, Some("popup-menu"), 3usize.into(), false);
    assert_eq!(state(), "doing", "context menu Start");

    // Inspector Status dropdown: Open, In progress, Done, Archived.
    press(cx, h, &["space"]);
    click_in(cx, h, None, "prop-status".into(), false);
    click_in(cx, h, Some("popup-menu"), 2usize.into(), false);
    assert_eq!(state(), "done", "status dropdown Done");
}

#[gpui_kit::test]
async fn details_pane_toggles(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    create(&ctx, "Something");
    let (h, view) = open_app(cx, ctx);
    let shown = |cx: &mut TestAppContext| view.read_with(cx, |v, _| v.test_show_details());

    assert!(!shown(cx), "details start hidden");
    press(cx, h, &["space"]);
    assert!(shown(cx));
    press(cx, h, &["space"]);
    assert!(!shown(cx));
    press(cx, h, &["enter"]);
    assert!(shown(cx));
    // Esc with no filters hides the details.
    press(cx, h, &["escape"]);
    assert!(!shown(cx));
    // Commenting opens them.
    press(cx, h, &["c"]);
    assert!(shown(cx));
}

#[gpui_kit::test]
async fn shell_switches_projects(cx: &mut TestAppContext) {
    use crate::shell::Shell;
    let (_a, first) = setup_project();
    let (_b, second) = setup_project();
    create(&second, "Only in second");
    let not_a_project = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::bind_keys(cx);
    });
    let mut shell = None;
    let h = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let start = StartOptions {
            no_semantic: true,
            ..Default::default()
        };
        let s = cx.new(|cx| {
            Shell::new(
                "ui-test".into(),
                Some(first.project_root.clone()),
                start,
                window,
                cx,
            )
        });
        shell = Some(s.clone());
        Root::new(s, window, cx)
    });
    let shell = shell.unwrap();
    let root_of = |cx: &mut TestAppContext| shell.read_with(cx, |s, cx| s.test_root(cx));
    assert_eq!(root_of(cx), Some(first.project_root.clone()));

    // A folder inside the second project opens the second project.
    let inner = second.project_root.join(".bones");
    cx.update_window(h.into(), |_, window, cx| {
        shell.update(cx, |s, cx| s.open(&inner, window, cx))
    })
    .unwrap();
    assert_eq!(root_of(cx), Some(second.project_root.clone()));
    let app = shell.read_with(cx, |s, _| s.test_app()).unwrap();
    assert_eq!(app.read_with(cx, |v, _| v.test_visible_ids().len()), 1);

    // A folder outside any project is refused and keeps the current one.
    cx.update_window(h.into(), |_, window, cx| {
        shell.update(cx, |s, cx| s.open(not_a_project.path(), window, cx))
    })
    .unwrap();
    assert_eq!(root_of(cx), Some(second.project_root.clone()));
}

#[gpui_kit::test]
async fn back_and_forward_follow_links(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    let a = create(&ctx, "Alpha");
    let b = create(&ctx, "Bravo");
    let c = create(&ctx, "Charlie");
    let (h, view) = open_app(cx, ctx);
    let sel = |cx: &mut TestAppContext| view.read_with(cx, |v, _| v.test_selected_id()).unwrap();

    view.update(cx, |v, cx| v.test_select(&a, cx));
    view.update(cx, |v, cx| v.navigate_to(&b, cx));
    view.update(cx, |v, cx| v.navigate_to(&c, cx));
    assert_eq!(sel(cx), c);

    press(cx, h, &["alt-left"]);
    assert_eq!(sel(cx), b);
    press(cx, h, &["alt-left"]);
    assert_eq!(sel(cx), a);
    assert!(!view.read_with(cx, |v, _| v.can_go_back()));
    press(cx, h, &["alt-right"]);
    assert_eq!(sel(cx), b);

    // Following a new link drops the forward history.
    view.update(cx, |v, cx| v.navigate_to(&a, cx));
    assert!(!view.read_with(cx, |v, _| v.can_go_forward()));
    press(cx, h, &["alt-left"]);
    assert_eq!(sel(cx), b);
}

#[gpui_kit::test]
async fn typing_in_search_does_not_trigger_shortcuts(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    create(&ctx, "Alpha");
    create(&ctx, "Bravo");
    let (h, view) = open_app(cx, ctx);
    press(cx, h, &["/"]);
    // j moves, a opens New bone, space shows details: none may fire here.
    type_text(cx, h, "ja x");
    press(cx, h, &["j", "a", "space"]);
    cx.update_window(h.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("dialog").is_none(), "no dialog opened");
    })
    .unwrap();
    assert!(!view.read_with(cx, |v, _| v.test_show_details()));
    let query = view.read_with(cx, |v, _| v.test_query());
    assert!(
        query.starts_with("ja x"),
        "typed text reached the box: {query:?}"
    );
}

#[gpui_kit::test]
async fn ctrl_plus_minus_zooms(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    create(&ctx, "Alpha");
    let (h, _view) = open_app(cx, ctx);
    let font = |cx: &mut TestAppContext| {
        cx.update(|cx| f32::from(gpui_kit::component::ActiveTheme::theme(cx).font_size))
    };
    cx.update(|cx| crate::theme::set_zoom(1., cx));
    let base = font(cx);
    assert_eq!(base, 14.);
    let (zin, zout, reset) = if cfg!(target_os = "macos") {
        ("cmd-=", "cmd--", "cmd-0")
    } else {
        ("ctrl-=", "ctrl--", "ctrl-0")
    };

    press(cx, h, &[zin]);
    assert_eq!(cx.update(|cx| crate::theme::zoom(cx)), 1.1);
    assert!((font(cx) - 15.4).abs() < 0.01);
    press(cx, h, &[zout, zout]);
    assert_eq!(cx.update(|cx| crate::theme::zoom(cx)), 0.9);
    assert!(font(cx) < base);
    press(cx, h, &[reset]);
    assert_eq!(font(cx), base);
}

#[gpui_kit::test]
async fn project_name_shows_when_sidebar_collapses(cx: &mut TestAppContext) {
    let (_dir, ctx) = setup_project();
    create(&ctx, "Alpha");
    let (h, _view) = open_app(cx, ctx);
    let has_switch = |cx: &mut TestAppContext| {
        cx.update_window(h.into(), |_, window, cx| {
            window.render_frame(cx);
            window.try_find("project-switch").is_some()
        })
        .unwrap()
    };
    // Expanded: the sidebar header names the project.
    assert!(!has_switch(cx));
    let key = if cfg!(target_os = "macos") {
        "cmd-b"
    } else {
        "ctrl-b"
    };
    press(cx, h, &[key]);
    assert!(
        has_switch(cx),
        "collapsed sidebar: toolbar names the project"
    );
    press(cx, h, &[key]);
    assert!(!has_switch(cx));
}
