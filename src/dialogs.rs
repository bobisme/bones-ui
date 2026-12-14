//! Dialog bodies. Each one is an entity that owns its inputs, so the dialog
//! builder (which GPUI Kit may run more than once) only has to attach it.

use crate::actions::{self, Ctx};
use crate::model::{DetailItem, EditableLink, RelType, Snapshot, WorkItem, kind_state_icon};
use crate::theme::u;
use anyhow::Result;
use bones_core::model::item::{Kind, Size, State, Urgency};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;
use std::collections::HashSet;

/// Emitted when the user presses Ctrl/Cmd+Enter inside a form.
pub struct SubmitRequested;

pub const KINDS: [&str; 3] = ["task", "goal", "bug"];
pub const SIZES: [&str; 6] = ["none", "xs", "s", "m", "l", "xl"];
pub const URGENCIES: [&str; 3] = ["urgent", "default", "punt"];
const URGENCY_LABELS: [&str; 3] = ["Urgent", "Normal", "Punt"];

fn field_label(text: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn error_line(error: Option<&String>, cx: &App) -> Option<Div> {
    error.map(|e| {
        div()
            .text_sm()
            .text_color(cx.theme().danger)
            .child(e.clone())
    })
}

fn segmented<V: 'static>(
    id: &'static str,
    labels: &[&'static str],
    selected: usize,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, usize) + 'static,
) -> TabBar {
    TabBar::new(id)
        .segmented()
        .small()
        .selected_index(selected)
        .on_click(cx.listener(move |this, ix: &usize, _, cx| {
            on_pick(this, *ix);
            cx.notify();
        }))
        .children(labels.iter().map(|l| Tab::new().label(*l)))
}

fn forward_submit<V: EventEmitter<SubmitRequested>>(
    state: &Entity<impl EventEmitter<InputEvent>>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    cx.subscribe_in(state, window, |_, _, event: &InputEvent, _, cx| {
        if let InputEvent::PressEnter {
            secondary: true, ..
        } = event
        {
            cx.emit(SubmitRequested);
        }
    })
}

// ---------------------------------------------------------------------------
// Create / edit a bone
// ---------------------------------------------------------------------------

pub struct BoneForm {
    pub edit_id: Option<String>,
    original_labels: Vec<String>,
    pub title: Entity<InputState>,
    description: Entity<TextareaState>,
    labels: Entity<InputState>,
    kind: usize,
    size: usize,
    urgency: usize,
    pub error: Option<String>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SubmitRequested> for BoneForm {}

impl BoneForm {
    pub fn new(edit: Option<&DetailItem>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("What needs doing?")
                .default_value(edit.map(|d| d.title.clone()).unwrap_or_default())
        });
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .placeholder("Description (Markdown)")
                .default_value(edit.and_then(|d| d.description.clone()).unwrap_or_default())
        });
        let labels = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("comma, separated, labels")
                .default_value(edit.map(|d| d.labels.join(", ")).unwrap_or_default())
        });
        let pos = |list: &[&str], v: Option<&str>, default: usize| {
            v.and_then(|v| list.iter().position(|x| *x == v))
                .unwrap_or(default)
        };
        let subs = vec![
            forward_submit(&title, window, cx),
            forward_submit(&description, window, cx),
            forward_submit(&labels, window, cx),
        ];
        Self {
            edit_id: edit.map(|d| d.id.clone()),
            original_labels: edit.map(|d| d.labels.clone()).unwrap_or_default(),
            kind: pos(&KINDS, edit.map(|d| d.kind.as_str()), 0),
            size: pos(&SIZES, edit.and_then(|d| d.size.as_deref()), 0),
            urgency: pos(&URGENCIES, edit.map(|d| d.urgency.as_str()), 1),
            title,
            description,
            labels,
            error: None,
            _subs: subs,
        }
    }

    /// Write the create or update events. Returns the bone id.
    pub fn submit(&mut self, ctx: &Ctx, cx: &mut Context<Self>) -> Result<String> {
        let title = self.title.read(cx).value().trim().to_string();
        if title.is_empty() {
            anyhow::bail!("A title is required");
        }
        let desc = self.description.read(cx).value().to_string();
        let description = (!desc.trim().is_empty()).then_some(desc);
        let labels: Vec<String> = self
            .labels
            .read(cx)
            .value()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let kind = match KINDS[self.kind] {
            "goal" => Kind::Goal,
            "bug" => Kind::Bug,
            _ => Kind::Task,
        };
        let size = SIZES[self.size].parse::<Size>().ok();
        let urgency_raw = URGENCIES[self.urgency];
        let urgency = match urgency_raw {
            "urgent" => Urgency::Urgent,
            "punt" => Urgency::Punt,
            _ => Urgency::Default,
        };

        let Some(item_id) = self.edit_id.clone() else {
            return actions::create_item(
                &ctx.project_root,
                &ctx.db_path,
                &ctx.agent,
                &title,
                description,
                kind,
                size,
                urgency,
                labels,
            );
        };

        let mut updates = vec![
            ("title".to_string(), json!(title)),
            ("description".to_string(), json!(description)),
            ("kind".to_string(), json!(kind.to_string())),
            ("size".to_string(), json!(size.map(|s| s.to_string()))),
            ("urgency".to_string(), json!(urgency_raw)),
        ];
        let current: HashSet<&String> = self.original_labels.iter().collect();
        let next: HashSet<&String> = labels.iter().collect();
        for label in &labels {
            if !current.contains(label) {
                updates.push(("labels".into(), json!({"action": "add", "label": label})));
            }
        }
        let mut removed: Vec<&&String> = current.difference(&next).collect();
        removed.sort_unstable();
        for label in removed {
            updates.push(("labels".into(), json!({"action": "remove", "label": label})));
        }
        actions::update_item_fields(
            &ctx.project_root,
            &ctx.db_path,
            &ctx.agent,
            &item_id,
            &updates,
        )?;
        Ok(item_id)
    }
}

impl Render for BoneForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_3()
            .child(field_label("Title", cx))
            .child(Input::new(&self.title))
            .child(field_label("Description", cx))
            .child(Textarea::new(&self.description).h(u(180.)))
            .child(
                h_flex()
                    .gap_6()
                    .flex_wrap()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label("Kind", cx))
                            .child(segmented(
                                "kind",
                                &["Task", "Goal", "Bug"],
                                self.kind,
                                cx,
                                |f, i| f.kind = i,
                            )),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label("Size", cx))
                            .child(segmented(
                                "size",
                                &["—", "XS", "S", "M", "L", "XL"],
                                self.size,
                                cx,
                                |f, i| f.size = i,
                            )),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(field_label("Urgency", cx))
                            .child(segmented(
                                "urgency",
                                &URGENCY_LABELS,
                                self.urgency,
                                cx,
                                |f, i| f.urgency = i,
                            )),
                    ),
            )
            .child(field_label("Labels", cx))
            .child(Input::new(&self.labels))
            .children(error_line(self.error.as_ref(), cx))
    }
}

// ---------------------------------------------------------------------------
// Close or reopen with an optional note
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NoteMode {
    Transition { target: State, reopen: bool },
}

impl NoteMode {
    /// The TUI's `x`: close an open/doing bone, reopen a done/archived one.
    pub fn toggle_for(state: &str) -> Option<Self> {
        match state {
            "done" | "archived" => Some(Self::Transition {
                target: State::Open,
                reopen: true,
            }),
            "open" | "doing" => Some(Self::Transition {
                target: State::Done,
                reopen: false,
            }),
            _ => None,
        }
    }

    pub fn title(self, id: &str) -> String {
        match self {
            Self::Transition { reopen: true, .. } => format!("Reopen {id}"),
            Self::Transition { .. } => format!("Close {id}"),
        }
    }

    pub fn ok_label(self) -> &'static str {
        match self {
            Self::Transition { reopen: true, .. } => "Reopen",
            Self::Transition { .. } => "Close bone",
        }
    }
}

pub struct NoteForm {
    pub item_id: String,
    pub mode: NoteMode,
    pub body: Entity<TextareaState>,
    pub error: Option<String>,
    _sub: Subscription,
}

impl EventEmitter<SubmitRequested> for NoteForm {}

impl NoteForm {
    pub fn new(
        item_id: String,
        mode: NoteMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = "Why? (optional, saved as a comment)";
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .placeholder(placeholder)
        });
        let sub = forward_submit(&body, window, cx);
        Self {
            item_id,
            mode,
            body,
            error: None,
            _sub: sub,
        }
    }

    pub fn submit(&mut self, ctx: &Ctx, cx: &mut Context<Self>) -> Result<String> {
        let body = self.body.read(cx).value().trim().to_string();
        let (root, db, agent, id) = (&ctx.project_root, &ctx.db_path, &ctx.agent, &self.item_id);
        match self.mode {
            NoteMode::Transition { target, reopen } => {
                if !body.is_empty() {
                    actions::add_comment(root, db, agent, id, &body)?;
                }
                let reason = (!body.is_empty()).then_some(body);
                actions::move_item_state(root, db, agent, id, target, reason, reopen)?;
                Ok(if reopen {
                    format!("Reopened {id}")
                } else {
                    format!("Closed {id}")
                })
            }
        }
    }
}

impl Render for NoteForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .child(Textarea::new(&self.body).h(u(200.)))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Ctrl+Enter to submit · Esc to cancel"),
            )
            .children(error_line(self.error.as_ref(), cx))
    }
}

// ---------------------------------------------------------------------------
// Add a link (the TUI's `L` picker)
// ---------------------------------------------------------------------------

pub struct LinkPicker {
    pub item_id: String,
    rel: usize,
    pub query: Entity<InputState>,
    candidates: Vec<WorkItem>,
    selected: Option<String>,
    pub error: Option<String>,
    _sub: Subscription,
}

impl EventEmitter<SubmitRequested> for LinkPicker {}

impl LinkPicker {
    pub fn new(
        item_id: String,
        snap: &Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search bones by id or title"));
        let sub = cx.subscribe_in(
            &query,
            window,
            |this: &mut Self, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    this.selected = this.filtered(cx).first().map(|i| i.item_id.clone());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => cx.emit(SubmitRequested),
                _ => {}
            },
        );
        let mut candidates: Vec<WorkItem> = snap
            .items
            .iter()
            .filter(|i| i.item_id != item_id)
            .cloned()
            .collect();
        // Open work first, then by recency.
        candidates.sort_by_key(|i| (crate::model::is_closed(&i.state), -i.updated_at_us));
        let selected = candidates.first().map(|i| i.item_id.clone());
        Self {
            item_id,
            rel: 1,
            query,
            candidates,
            selected,
            error: None,
            _sub: sub,
        }
    }

    fn filtered(&self, cx: &App) -> Vec<&WorkItem> {
        let q = self.query.read(cx).value().trim().to_ascii_lowercase();
        self.candidates
            .iter()
            .filter(|i| {
                q.is_empty()
                    || i.item_id.to_ascii_lowercase().contains(&q)
                    || i.title.to_ascii_lowercase().contains(&q)
            })
            .take(200)
            .collect()
    }

    pub fn submit(&mut self, ctx: &Ctx, _cx: &mut Context<Self>) -> Result<String> {
        let Some(target) = self.selected.clone() else {
            anyhow::bail!("Pick a bone to link to");
        };
        actions::add_relationship(ctx, RelType::ALL[self.rel], &self.item_id, &target)
    }
}

impl Render for LinkPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels: Vec<&'static str> = RelType::ALL.iter().map(|r| r.label()).collect();
        let selected = self.selected.clone();
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = self
            .filtered(cx)
            .into_iter()
            .map(|item| {
                let id = item.item_id.clone();
                let is_sel = selected.as_deref() == Some(id.as_str());
                h_flex()
                    .id(SharedString::from(format!("pick-{id}")))
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .when(is_sel, |d| d.bg(theme.list_active))
                    .hover(|d| d.bg(theme.list_hover))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(kind_state_icon(&item.kind, &item.state)),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(id.clone()),
                    )
                    .child(div().text_sm().truncate().child(item.title.clone()))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.selected = Some(id.clone());
                        if ev.click_count() >= 2 {
                            cx.emit(SubmitRequested);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_sm().child(format!("{} …", self.item_id)))
                    .child(segmented("rel", &labels, self.rel, cx, |f, i| f.rel = i)),
            )
            .child(Input::new(&self.query))
            .child(
                v_flex()
                    .id("pick-list")
                    .h(u(300.))
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .p_1()
                    .overflow_y_scrollbar()
                    .children(rows),
            )
            .children(error_line(self.error.as_ref(), cx))
    }
}

// ---------------------------------------------------------------------------
// Edit existing links (the TUI's `E` modal)
// ---------------------------------------------------------------------------

pub struct LinkEditor {
    pub item_id: String,
    pub links: Vec<EditableLink>,
    pub error: Option<String>,
}

impl EventEmitter<SubmitRequested> for LinkEditor {}

impl LinkEditor {
    pub fn new(item_id: String, links: Vec<EditableLink>) -> Self {
        Self {
            item_id,
            links,
            error: None,
        }
    }

    pub fn submit(&mut self, ctx: &Ctx, _cx: &mut Context<Self>) -> Result<String> {
        let n = actions::apply_link_changes(ctx, &self.item_id, &self.links)?;
        Ok(if n == 0 {
            "No link changes".to_string()
        } else {
            format!("Updated {n} link(s)")
        })
    }
}

impl Render for LinkEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut rows = Vec::new();
        for (ix, link) in self.links.iter().enumerate() {
            let family = link.original_rel.family();
            let labels: Vec<&'static str> = family.iter().map(|r| r.label()).collect();
            let sel = family.iter().position(|r| *r == link.current).unwrap_or(0);
            let deleted = link.deleted;
            rows.push(
                h_flex()
                    .gap_3()
                    .py_1()
                    .items_center()
                    .child(
                        TabBar::new(SharedString::from(format!("link-type-{ix}")))
                            .segmented()
                            .xsmall()
                            .selected_index(sel)
                            .on_click(cx.listener(move |this, i: &usize, _, cx| {
                                let fam = this.links[ix].original_rel.family();
                                this.links[ix].current = fam[*i];
                                cx.notify();
                            }))
                            .children(labels.iter().map(|l| Tab::new().label(*l))),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_xs()
                            .text_color(theme.cyan)
                            .when(deleted, |d| d.line_through())
                            .child(link.peer_id.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .truncate()
                            .when(deleted, |d| {
                                d.line_through().text_color(theme.muted_foreground)
                            })
                            .child(link.peer_title.clone().unwrap_or_default()),
                    )
                    .child(
                        Button::new(SharedString::from(format!("link-del-{ix}")))
                            .xsmall()
                            .map(|b| if deleted { b.ghost() } else { b.danger() })
                            .label(if deleted { "Undo" } else { "Remove" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.links[ix].deleted = !this.links[ix].deleted;
                                cx.notify();
                            })),
                    )
                    .when(link.is_changed() && !deleted, |d| {
                        d.child(div().text_xs().text_color(theme.warning).child("changed"))
                    }),
            );
        }
        v_flex()
            .gap_1()
            .children(rows)
            .children(error_line(self.error.as_ref(), cx))
    }
}
