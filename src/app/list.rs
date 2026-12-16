//! The center pane: title bar with search and sort, then the bone table.

use super::*;
use crate::model::{WorkItem, relative_ts};
use crate::theme::u;
use gpui_kit::component::{
    Selectable as _,
    input::Input,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
};

const ROW_HEIGHT: f32 = 34.;
const INDENT: f32 = 18.;
// Values are at most three characters ("XL", "12w").
const SIZE_W: f32 = 12.;
const UPDATED_W: f32 = 28.;

impl BonesApp {
    /// The one show/hide-details button: always the top-right corner.
    pub(super) fn details_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Button::new("toggle-details")
            .ghost()
            .small()
            .icon(Lucide::PanelRight)
            .selected(self.show_details)
            .tooltip(if self.show_details {
                "Hide details (Space)"
            } else {
                "Show details (Space)"
            })
            .on_click(cx.listener(|this, _, _, cx| this.set_show_details(!this.show_details, cx)))
    }

    fn list_title(&self) -> String {
        let f = &self.opts.filter;
        let mut parts = vec![self.opts.view.label().to_string()];
        if let Some(k) = &f.kind {
            parts.push(format!("{k}s"));
        }
        if let Some(u) = &f.urgency {
            parts.push(icons::urgency_label(u).to_lowercase());
        }
        if let Some(l) = &f.label {
            parts.push(format!("#{l}"));
        }
        parts.join(" · ")
    }

    fn render_list_header(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let shown = self
            .rows
            .iter()
            .filter(|r| matches!(r.row, Row::Bone { .. }))
            .count();
        let sort = self.opts.sort;
        let this = cx.entity().downgrade();
        let filtered = self.has_filters() || !self.opts.filter.search_query.is_empty();

        v_flex()
            .flex_none()
            .px_4()
            .pt_3()
            .pb_2()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("toggle-sidebar")
                            .ghost()
                            .small()
                            .icon(IconName::PanelLeft)
                            .tooltip("Toggle sidebar")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx)),
                            ),
                    )
                    // The sidebar header names the project; when it is
                    // collapsed to icons, name it here instead.
                    .when(self.sidebar_collapsed_now, |d| {
                        let this = cx.entity().downgrade();
                        let current = self.project_root().to_path_buf();
                        d.child(
                            Button::new("project-switch")
                                .ghost()
                                .small()
                                .icon(Lucide::Bone)
                                .label(self.project_name.clone())
                                .tooltip(crate::settings::display_path(&current))
                                .dropdown_menu(move |menu, _, cx| {
                                    sidebar::project_menu(menu, &this, &current, cx)
                                }),
                        )
                        .child(
                            Icon::new(IconName::ChevronRight)
                                .small()
                                .text_color(theme.muted_foreground),
                        )
                    })
                    .child(
                        div()
                            .text_lg()
                            .font_semibold()
                            .truncate()
                            .child(self.list_title()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(shown.to_string()),
                    )
                    .when(self.graph_mode && self.graph.layout.unlinked > 0, |d| {
                        let n = self.graph.layout.unlinked;
                        d.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .whitespace_nowrap()
                                .child(format!("· {n} unlinked not shown")),
                        )
                    })
                    .when(filtered, |d| {
                        d.child(
                            Button::new("clear-filters")
                                .ghost()
                                .xsmall()
                                .icon(Lucide::X)
                                .label("Clear filters")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.clear_filters(window, cx)
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("new-bone")
                            .primary()
                            .small()
                            .icon(IconName::Plus)
                            .label("New bone")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_bone_form(false, window, cx)
                            })),
                    )
                    // With details showing, the toggle lives in the details
                    // bar instead, so it stays in the window's top-right corner.
                    .when(!self.show_details, |d| d.child(self.details_toggle(cx))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .key_context(SEARCH_CONTEXT)
                            .on_action(cx.listener(Self::on_focus_list))
                            .child(
                                Input::new(&self.search_input)
                                    .small()
                                    .cleanable(true)
                                    .prefix(
                                        Icon::new(IconName::Search)
                                            .small()
                                            .text_color(theme.muted_foreground),
                                    ),
                            ),
                    )
                    .child({
                        let this = cx.entity().downgrade();
                        let (labels, details) = (self.show_labels, self.show_details);
                        let sidebar = !self.sidebar_collapsed_now;
                        Button::new("view-options")
                            .outline()
                            .small()
                            .icon(Lucide::SlidersHorizontal)
                            .label("View")
                            .dropdown_menu(move |menu: PopupMenu, _, _| {
                                let act =
                                    |f: fn(&mut BonesApp, &mut Window, &mut Context<BonesApp>)| {
                                        let this = this.clone();
                                        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                                            let _ = this.update(cx, |this, cx| f(this, window, cx));
                                        }
                                    };
                                menu.item(
                                    PopupMenuItem::new("Show labels")
                                        .checked(labels)
                                        .on_click(act(|t, _, cx| t.toggle_labels(cx))),
                                )
                                .item(
                                    PopupMenuItem::new("Show details  (Space)")
                                        .checked(details)
                                        .on_click(act(|t, _, cx| {
                                            t.set_show_details(!t.show_details, cx)
                                        })),
                                )
                                .item(
                                    PopupMenuItem::new("Show sidebar  (Ctrl+B)")
                                        .checked(sidebar)
                                        .on_click(act(|t, w, cx| t.toggle_sidebar(w, cx))),
                                )
                            })
                    })
                    .child(
                        h_flex()
                            .child(
                                Button::new("mode-list")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::List)
                                    .selected(!self.graph_mode)
                                    .tooltip("List (V)")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.set_graph_mode(false, cx)
                                        }),
                                    ),
                            )
                            .child(
                                Button::new("mode-graph")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::Workflow)
                                    .selected(self.graph_mode)
                                    .tooltip("Dependency graph (V)")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.set_graph_mode(true, cx)),
                                    ),
                            ),
                    )
                    .when(self.graph_mode, |d| {
                        d.child(
                            Button::new("fit-graph")
                                .outline()
                                .small()
                                .icon(Lucide::Scan)
                                .label("Fit")
                                .tooltip("Fit the graph in view (F)")
                                .on_click(cx.listener(|this, _, _, cx| this.fit_graph(cx))),
                        )
                    })
                    .when(!self.graph_mode, |d| {
                        d.child(
                            Button::new("sort")
                                .outline()
                                .small()
                                .icon(Lucide::ArrowUpDown)
                                .label(sort_title(sort))
                                .dropdown_menu(move |menu: PopupMenu, _, _| {
                                    SORTS.iter().fold(menu.label("Sort by"), |menu, &s| {
                                        let this = this.clone();
                                        menu.item(
                                            PopupMenuItem::new(sort_title(s))
                                                .checked(s == sort)
                                                .on_click(move |_, _, cx| {
                                                    let _ = this.update(cx, |this, cx| {
                                                        this.set_sort(s, cx)
                                                    });
                                                }),
                                        )
                                    })
                                }),
                        )
                    }),
            )
    }

    fn render_column_header(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .h(u(28.))
            .pl_4()
            .pr_3()
            .gap_2()
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.secondary.opacity(0.4))
            .child(div().w(u(16.)))
            .child(div().flex_1().child("Title"))
            .child(
                h_flex()
                    .id("size-header")
                    .w(u(SIZE_W))
                    .justify_center()
                    .child(Icon::new(Lucide::Ruler).xsmall())
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new("Size").build(window, cx)
                    }),
            )
            .child(
                h_flex()
                    .id("updated-header")
                    .w(u(UPDATED_W))
                    .justify_end()
                    .child(Icon::new(Lucide::Clock).xsmall())
                    .tooltip(|window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new("Last updated").build(window, cx)
                    }),
            )
    }

    pub(super) fn render_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let count = self.rows.len();
        let body = if self.graph_mode {
            self.render_graph(window, cx)
        } else if count == 0 {
            self.render_empty(cx).into_any_element()
        } else {
            uniform_list(
                "bones",
                count,
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    range.map(|ix| this.render_row(ix, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.list_scroll)
            .size_full()
            .into_any_element()
        };

        v_flex()
            .size_full()
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrev, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| this.step(isize::MIN / 2, cx)))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| this.step(isize::MAX / 2, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.step(15, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.step(-15, cx)))
            .on_action(cx.listener(Self::on_collapse))
            .on_action(cx.listener(Self::on_expand))
            .on_action(cx.listener(|this, _: &EditBone, w, cx| this.open_bone_form(true, w, cx)))
            .on_action(cx.listener(Self::on_add_comment))
            .on_action(cx.listener(|this, _: &ToggleClosed, w, cx| this.open_note(None, w, cx)))
            .on_action(cx.listener(Self::on_start))
            .on_action(cx.listener(|this, _: &AddLink, w, cx| this.open_link_picker(w, cx)))
            .on_action(cx.listener(|this, _: &EditLinks, w, cx| this.open_links_editor(w, cx)))
            .on_action(cx.listener(Self::on_cycle_sort))
            .on_action(cx.listener(|this, _: &ToggleDone, _, cx| this.toggle_done(cx)))
            .on_action(cx.listener(Self::on_copy_id))
            .on_action(cx.listener(|this, _: &ShowHelp, w, cx| this.open_help(w, cx)))
            .on_action(cx.listener(Self::on_clear_filters))
            .on_action(cx.listener(|this, _: &ToggleDetails, _, cx| {
                this.set_show_details(!this.show_details, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenDetails, _, cx| this.set_show_details(true, cx)))
            .child(self.render_list_header(cx))
            .on_action(
                cx.listener(|this, _: &ToggleGraph, _, cx| {
                    this.set_graph_mode(!this.graph_mode, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &FitGraph, _, cx| {
                if this.graph_mode {
                    this.fit_graph(cx)
                }
            }))
            .when(!self.graph_mode, |d| d.child(self.render_column_header(cx)))
            .child({
                // One menu for the list, built for the selected bone: a right
                // click selects the row first, and Shift+F10 opens it too.
                let this = cx.entity().downgrade();
                div()
                    .id("list-body")
                    // The list's single-key shortcuts apply only here, not
                    // in the search box above.
                    .key_context(LIST_CONTEXT)
                    .track_focus(&self.list_focus)
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .child(body)
                    .context_menu(move |menu, _, cx| {
                        let item = this.upgrade().and_then(|app| {
                            let app = app.read(cx);
                            let id = app.selected_id()?;
                            app.snapshot.find(&id).cloned()
                        });
                        match item {
                            Some(item) => bone_menu(menu, &this, &item),
                            None => menu,
                        }
                    })
            })
    }

    fn render_empty(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let searching = !self.opts.filter.search_query.trim().is_empty();
        let (icon, title, hint) = if self.snapshot.items.is_empty() {
            (
                Icon::new(Lucide::Bone),
                "No bones yet".to_string(),
                "Press A or click New bone to create the first one.".to_string(),
            )
        } else if searching {
            (
                Icon::new(IconName::Search),
                format!(
                    "Nothing matches \u{201c}{}\u{201d}",
                    self.opts.filter.search_query.trim()
                ),
                "Try fewer words, or another view.".to_string(),
            )
        } else {
            (
                Icon::new(IconName::Inbox),
                "Nothing here".to_string(),
                "No bones match this view and filters.".to_string(),
            )
        };
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                icon.size(u(40.))
                    .text_color(theme.muted_foreground.opacity(0.6)),
            )
            .child(div().text_base().font_semibold().child(title))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(hint),
            )
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let r = &self.rows[ix];
        let (item, depth) = match &r.row {
            Row::DoneDivider => {
                return h_flex()
                    .id(("row", ix))
                    .w_full()
                    .h(u(ROW_HEIGHT))
                    .px_4()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .font_semibold()
                    .text_color(theme.muted_foreground)
                    .bg(theme.secondary.opacity(0.4))
                    .child(Icon::new(IconName::CircleCheck).xsmall())
                    .child(format!("Closed · {}", self.snapshot.done_count()))
                    .into_any_element();
            }
            Row::Bone { item, depth } => (item, *depth),
        };
        let selected = self.selected == Some(ix);
        let closed = model::is_closed(&item.state);
        let blocked = self.snapshot.blocked.contains(&item.item_id);
        let (status_icon, status_color) = icons::row(&item.state, &item.kind, blocked, cx);
        let collapsed = self.collapsed.contains(&item.item_id);
        let id = item.item_id.clone();

        // Closed and punted bones step back; open work stays bright.
        let title_color = if closed || item.urgency == "punt" {
            theme.muted_foreground
        } else {
            theme.foreground
        };

        let disclosure = if r.has_children {
            let id = id.clone();
            div()
                .id(("disclose", ix))
                .size(u(16.))
                .flex_none()
                .rounded_sm()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.muted_foreground)
                .hover(|s| s.bg(theme.secondary_hover))
                .child(
                    Icon::new(if collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .xsmall(),
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_collapsed(&id, cx)))
                .into_any_element()
        } else {
            div().w(u(16.)).flex_none().into_any_element()
        };

        let progress = self.snapshot.progress.get(&item.item_id).copied();
        let is_goal = item.kind == "goal";

        let mut labels = h_flex().gap_1().flex_none();
        for l in item.labels.iter().take(2) {
            labels = labels.child(icons::label_tag(l, cx).child(l.clone()));
        }
        if item.labels.len() > 2 {
            labels = labels.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!("+{}", item.labels.len() - 2)),
            );
        }

        let (urg_icon, urg_color) = icons::urgency(&item.urgency, cx);

        h_flex()
            .id(("row", ix))
            .w_full()
            .h(u(ROW_HEIGHT))
            .pl(u(16. + depth as f32 * INDENT))
            .pr_3()
            .gap_2()
            .items_center()
            .text_sm()
            .border_b_1()
            .border_color(theme.border.opacity(0.5))
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.list_active))
            .when(!selected, |d| d.hover(|s| s.bg(theme.list_hover)))
            .child(disclosure)
            .child(status_icon.small().text_color(status_color).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(u(80.))
                    .truncate()
                    .text_color(title_color)
                    .when(is_goal, |d| d.font_semibold())
                    .when(!is_goal && item.urgency == "urgent" && !closed, |d| {
                        d.font_medium()
                    })
                    .child(item.title.clone()),
            )
            .when(item.urgency != "default", |d| {
                d.child(urg_icon.small().text_color(urg_color).flex_none())
            })
            .when_some(progress, |d, (done, total)| {
                d.child(progress_bar(done, total, &theme))
            })
            .when(!self.compact_rows, |d| d.child(labels))
            .child({
                let size = item.size.clone();
                h_flex()
                    .id(("size", ix))
                    .w(u(SIZE_W))
                    .flex_none()
                    .justify_center()
                    .when_some(size.clone(), |d, s| {
                        d.child(size_dots(&s, theme.muted_foreground))
                    })
                    .when_some(size, |d, s| {
                        d.tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(format!(
                                "Size {}",
                                s.to_uppercase()
                            ))
                            .build(window, cx)
                        })
                    })
            })
            .child(
                div()
                    .w(u(UPDATED_W))
                    .flex_none()
                    .text_right()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(relative_ts(item.updated_at_us)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.list_focus.focus(window, cx);
                    this.select_row(ix, cx);
                    if ev.click_count == 2 {
                        this.set_show_details(true, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    this.list_focus.focus(window, cx);
                    this.select_row(ix, cx);
                }),
            )
            .into_any_element()
    }
}

/// Right-click menu for a bone.
fn bone_menu(menu: PopupMenu, this: &WeakEntity<BonesApp>, item: &WorkItem) -> PopupMenu {
    let id = item.item_id.clone();
    let closed = model::is_closed(&item.state);
    let act = |f: fn(&mut BonesApp, &mut Window, &mut Context<BonesApp>)| {
        let this = this.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| f(this, window, cx));
        }
    };
    let set_state = |target: State| {
        let this = this.clone();
        let id = id.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.set_state(&id, target, window, cx));
        }
    };
    let copy = {
        let this = this.clone();
        let id = id.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.copy_id(&id, window, cx));
        }
    };

    let menu = menu
        .item(
            PopupMenuItem::new("Edit…")
                .icon(Lucide::Pencil)
                .on_click(act(|t, w, cx| t.open_bone_form(true, w, cx))),
        )
        .item(
            PopupMenuItem::new("Comment")
                .icon(Lucide::MessageSquare)
                .on_click(act(|t, w, cx| t.on_add_comment(&AddComment, w, cx))),
        )
        .separator();
    let menu = if closed {
        menu.item(
            PopupMenuItem::new("Reopen…")
                .icon(Lucide::Circle)
                .on_click(act(|t, w, cx| t.open_note(None, w, cx))),
        )
    } else {
        menu.when(item.state != "doing", |m| {
            m.item(
                PopupMenuItem::new("Start")
                    .icon(Lucide::CircleDot)
                    .on_click(set_state(State::Doing)),
            )
        })
        .item(
            PopupMenuItem::new("Close…")
                .icon(IconName::CircleCheck)
                .on_click(act(|t, w, cx| t.open_note(None, w, cx))),
        )
        .item(
            PopupMenuItem::new("Archive")
                .icon(Lucide::Archive)
                .on_click(set_state(State::Archived)),
        )
    };
    menu.separator()
        .item(
            PopupMenuItem::new("Add link…")
                .icon(Lucide::Link)
                .on_click(act(|t, w, cx| t.open_link_picker(w, cx))),
        )
        .item(
            PopupMenuItem::new("Edit links…")
                .icon(Lucide::Unlink)
                .on_click(act(|t, w, cx| t.open_links_editor(w, cx))),
        )
        .separator()
        .item(
            PopupMenuItem::new(format!("Copy id {id}"))
                .icon(IconName::Copy)
                .on_click(copy),
        )
}

/// A parent's sub-bones done, as a small bar and "3/7".
fn progress_bar(done: usize, total: usize, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    let frac = if total == 0 {
        0.
    } else {
        done as f32 / total as f32
    };
    let fill = if done == total {
        theme.green
    } else {
        theme.blue
    };
    h_flex()
        .flex_none()
        .gap_1p5()
        .items_center()
        .child(
            div()
                .w(u(36.))
                .h(u(4.))
                .rounded_full()
                .bg(theme.muted)
                .child(div().h_full().w(u(36. * frac)).rounded_full().bg(fill)),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(format!("{done}/{total}")),
        )
}

/// The TUI's braille size marker (⠁ ⠉ ⠛ ⠿ ⣿), drawn as dots so it does not
/// depend on font coverage: a 2×4 cell filling one more row per size step.
/// Unfilled positions are faint, so sizes compare at a glance.
fn size_dots(size: &str, color: Hsla) -> impl IntoElement {
    // Raised dots per row (left, right), top to bottom.
    let rows: [(bool, bool); 4] = match size {
        "xs" => [
            (true, false),
            (false, false),
            (false, false),
            (false, false),
        ],
        "s" => [(true, true), (false, false), (false, false), (false, false)],
        "m" => [(true, true), (true, true), (false, false), (false, false)],
        "l" => [(true, true), (true, true), (true, true), (false, false)],
        _ => [(true, true); 4],
    };
    let dot = move |on: bool| {
        div()
            .size(u(3.))
            .rounded_full()
            .bg(if on { color } else { color.opacity(0.18) })
    };
    v_flex().gap(u(1.5)).children(
        rows.into_iter()
            .map(move |(l, r)| h_flex().gap(u(1.5)).child(dot(l)).child(dot(r))),
    )
}
