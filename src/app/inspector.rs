//! The right pane: the selected bone, with editable properties,
//! relationships, description and an activity feed with a comment box.

use super::*;
use crate::dialogs::{KINDS, SIZES, URGENCIES};
use crate::model::{DetailRef, format_ts, relative_ts};
use crate::theme::u;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::{
    avatar::Avatar,
    input::Textarea,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    text::TextView,
};

const STATES: [State; 4] = [State::Open, State::Doing, State::Done, State::Archived];

impl BonesApp {
    pub(super) fn render_inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(d) = self.detail.clone() else {
            return v_flex()
                .size_full()
                .bg(theme.background)
                .child(
                    h_flex()
                        .flex_none()
                        .h(u(44.))
                        .px_4()
                        .justify_end()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(self.details_toggle(cx)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .child(
                            Icon::new(Lucide::Bone)
                                .size(u(44.))
                                .text_color(theme.muted_foreground.opacity(0.5)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("Select a bone to see its details"),
                        ),
                )
                .into_any_element();
        };

        v_flex()
            .size_full()
            .bg(theme.background)
            .child(self.render_inspector_bar(&d, cx))
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .id("inspector-scroll")
                        .px_6()
                        .py_5()
                        .gap_5()
                        .child(
                            div()
                                .text_2xl()
                                .font_bold()
                                .line_height(rems(2.0))
                                .child(d.title.clone()),
                        )
                        .child(self.render_properties(&d, cx))
                        .child(self.render_description(&d, cx))
                        .child(self.render_relations(&d, cx))
                        .child(self.render_activity(&d, window, cx))
                        .overflow_y_scrollbar(),
                ),
            )
            .into_any_element()
    }

    fn render_inspector_bar(&self, d: &DetailItem, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut crumbs = h_flex().gap_1().items_center().min_w_0().flex_1().text_sm();
        // Breadcrumb: ancestors up to the root, then this bone's id.
        let mut chain = Vec::new();
        let mut cur = d.parent_id.clone();
        while let Some(p) = cur {
            if chain.contains(&p) || chain.len() > 6 {
                break;
            }
            cur = self.snapshot.parent_map.get(&p).cloned().flatten();
            chain.push(p);
        }
        for p in chain.into_iter().rev() {
            let title = self
                .snapshot
                .find(&p)
                .map(|i| i.title.clone())
                .unwrap_or_else(|| p.clone());
            let id = p.clone();
            crumbs = crumbs
                .child(
                    div()
                        .id(SharedString::from(format!("crumb-{p}")))
                        .max_w(u(180.))
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground))
                        .child(title)
                        .on_click(cx.listener(move |this, _, _, cx| this.navigate_to(&id, cx))),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                );
        }
        crumbs = crumbs.child(
            div()
                .font_family(theme.mono_font_family.clone())
                .text_xs()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .bg(theme.secondary)
                .child(d.id.clone()),
        );

        let id = d.id.clone();
        h_flex()
            .flex_none()
            .h(u(44.))
            .px_4()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(
                Button::new("nav-back")
                    .ghost()
                    .small()
                    .icon(Lucide::ArrowLeft)
                    .disabled(!self.can_go_back())
                    .tooltip("Back (Alt+←)")
                    .on_click(cx.listener(|this, _, _, cx| this.go_back(cx))),
            )
            .child(
                Button::new("nav-forward")
                    .ghost()
                    .small()
                    .icon(Lucide::ArrowRight)
                    .disabled(!self.can_go_forward())
                    .tooltip("Forward (Alt+→)")
                    .on_click(cx.listener(|this, _, _, cx| this.go_forward(cx))),
            )
            .child(div().w(px(1.)).h(u(18.)).mx_1().bg(theme.border))
            .child(crumbs)
            .child(
                Button::new("copy-id")
                    .ghost()
                    .small()
                    .icon(IconName::Copy)
                    .tooltip("Copy id (Y)")
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.copy_id(&id, window, cx)),
                    ),
            )
            .child(
                Button::new("add-link")
                    .ghost()
                    .small()
                    .icon(Lucide::Link)
                    .tooltip("Add link (Shift+L)")
                    .on_click(cx.listener(|this, _, window, cx| this.open_link_picker(window, cx))),
            )
            .child(
                Button::new("edit")
                    .ghost()
                    .small()
                    .icon(Lucide::Pencil)
                    .tooltip("Edit (E)")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_bone_form(true, window, cx)),
                    ),
            )
            .child(div().w(px(1.)).h(u(18.)).mx_1().bg(theme.border))
            .child(self.close_button(d, cx))
            .child(div().w(px(1.)).h(u(18.)).mx_1().bg(theme.border))
            .child(self.details_toggle(cx))
    }

    fn close_button(&self, d: &DetailItem, cx: &mut Context<Self>) -> impl IntoElement {
        let closed = model::is_closed(&d.state);
        let b = Button::new("close-bone")
            .small()
            .on_click(cx.listener(|this, _, window, cx| this.open_note(None, window, cx)));
        if closed {
            b.outline().icon(Lucide::Circle).label("Reopen")
        } else {
            b.outline().icon(IconName::CircleCheck).label("Mark done")
        }
    }

    fn render_properties(&self, d: &DetailItem, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let this = cx.entity().downgrade();
        let id = d.id.clone();
        let blocked = self.snapshot.blocked.contains(&d.id);

        let prop = |label: &'static str, value: AnyElement| {
            h_flex()
                .min_h(u(30.))
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(u(96.))
                        .flex_none()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(h_flex().flex_1().min_w_0().child(value))
        };

        // A ghost button showing the value that opens a menu of choices.
        let picker = |key: &'static str,
                      icon: Icon,
                      icon_color: Hsla,
                      label: String,
                      build: Box<dyn Fn(PopupMenu) -> PopupMenu>| {
            Button::new(SharedString::from(format!("prop-{key}")))
                .ghost()
                .small()
                .child(
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .child(icon.small().text_color(icon_color))
                        .child(label),
                )
                .dropdown_menu(move |menu, _, _| build(menu))
                .into_any_element()
        };

        let (status_icon, status_color) = icons::status(&d.state, blocked, cx);
        let status = {
            let this = this.clone();
            let id = id.clone();
            let current = d.state.clone();
            picker(
                "status",
                status_icon,
                status_color,
                if blocked {
                    "Blocked".to_string()
                } else {
                    icons::status_label(&d.state).to_string()
                },
                Box::new(move |menu| {
                    STATES.iter().fold(menu, |menu, &s| {
                        let (this, id) = (this.clone(), id.clone());
                        let name = s.to_string();
                        menu.item(
                            PopupMenuItem::new(icons::status_label(&name))
                                .checked(current == name)
                                .on_click(move |_, window, cx| {
                                    let _ = this
                                        .update(cx, |this, cx| this.set_state(&id, s, window, cx));
                                }),
                        )
                    })
                }),
            )
        };

        let field_menu = |field: &'static str,
                          values: &'static [&'static str],
                          current: String,
                          label: fn(&str) -> String| {
            let this = this.clone();
            let id = id.clone();
            Box::new(move |menu: PopupMenu| {
                values.iter().fold(menu, |menu, &v| {
                    let (this, id) = (this.clone(), id.clone());
                    let value = if field == "size" && v == "none" {
                        serde_json::Value::Null
                    } else {
                        json!(v)
                    };
                    menu.item(PopupMenuItem::new(label(v)).checked(current == v).on_click(
                        move |_, window, cx| {
                            let value = value.clone();
                            let _ = this.update(cx, |this, cx| {
                                this.set_field(&id, field, value, window, cx)
                            });
                        },
                    ))
                })
            }) as Box<dyn Fn(PopupMenu) -> PopupMenu>
        };

        let (urg_icon, urg_color) = icons::urgency(&d.urgency, cx);
        let priority = picker(
            "priority",
            urg_icon,
            urg_color,
            icons::urgency_label(&d.urgency).to_string(),
            field_menu("urgency", &URGENCIES, d.urgency.clone(), |v| {
                icons::urgency_label(v).to_string()
            }),
        );
        let size = picker(
            "size",
            Icon::new(Lucide::Ruler),
            theme.muted_foreground,
            icons::size_label(d.size.as_deref()),
            field_menu(
                "size",
                &SIZES,
                d.size.clone().unwrap_or_else(|| "none".into()),
                |v| {
                    if v == "none" {
                        "No size".into()
                    } else {
                        v.to_uppercase()
                    }
                },
            ),
        );
        let kind_icon = icons::kind(&d.kind, cx)
            .unwrap_or((Icon::new(Lucide::ListTodo), theme.muted_foreground));
        let kind = picker(
            "kind",
            kind_icon.0,
            kind_icon.1,
            capitalize(&d.kind),
            field_menu("kind", &KINDS, d.kind.clone(), capitalize),
        );

        let labels = if d.labels.is_empty() {
            muted_text("None", &theme)
        } else {
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(d.labels.iter().map(|l| {
                    let l2 = l.clone();
                    div()
                        .id(SharedString::from(format!("prop-label-{l}")))
                        .cursor_pointer()
                        .child(icons::label_tag(l, cx).child(l.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_filter(|f| &mut f.label, &l2, cx)
                        }))
                }))
                .into_any_element()
        };

        let assignees = if d.assignees.is_empty() {
            muted_text("Unassigned", &theme)
        } else {
            h_flex()
                .gap_2()
                .children(d.assignees.iter().map(|a| {
                    h_flex()
                        .gap_1()
                        .text_sm()
                        .child(Avatar::new().name(a.clone()).xsmall())
                        .child(a.clone())
                }))
                .into_any_element()
        };

        let dates = div()
            .flex_1()
            .min_w_0()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(format!(
                "Created {} · updated {}",
                format_ts(d.created_at_us),
                match relative_ts(d.updated_at_us).as_str() {
                    "now" => "just now".to_string(),
                    ago => format!("{ago} ago"),
                }
            ))
            .into_any_element();

        v_flex()
            .gap_0p5()
            .child(prop("Status", status))
            .child(prop("Priority", priority))
            .child(prop("Size", size))
            .child(prop("Kind", kind))
            .child(prop("Labels", labels))
            .child(prop("Assignees", assignees))
            .child(prop("Dates", dates))
    }

    fn render_description(&self, d: &DetailItem, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let body = match d.description.as_deref().map(str::trim) {
            Some(text) if !text.is_empty() => TextView::markdown(
                SharedString::from(format!("desc-{}", d.id)),
                text.to_string(),
            )
            .selectable(true)
            .into_any_element(),
            _ => div()
                .id("add-description")
                .text_sm()
                .text_color(theme.muted_foreground)
                .cursor_pointer()
                .hover(|s| s.text_color(theme.foreground))
                .child("Add a description…")
                .on_click(cx.listener(|this, _, window, cx| this.open_bone_form(true, window, cx)))
                .into_any_element(),
        };
        v_flex()
            .gap_2()
            .child(section_title("Description", None, &theme))
            .child(body)
    }

    fn render_relations(&self, d: &DetailItem, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let children: Vec<DetailRef> = self
            .snapshot
            .children_of(&d.id)
            .into_iter()
            .map(|i| DetailRef {
                id: i.item_id.clone(),
                title: Some(i.title.clone()),
            })
            .collect();
        let groups: [(&str, &[DetailRef]); 4] = [
            ("Blocked by", &d.blockers),
            ("Blocks", &d.blocked),
            ("Related", &d.relationships),
            ("Sub-bones", &children),
        ];
        if groups.iter().all(|(_, refs)| refs.is_empty()) {
            return div().into_any_element();
        }
        let mut col = v_flex()
            .gap_3()
            .child(section_title("Relationships", None, &theme));
        for (name, refs) in groups {
            if refs.is_empty() {
                continue;
            }
            col = col.child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(theme.muted_foreground)
                            .pb_0p5()
                            .child(format!("{name} · {}", refs.len())),
                    )
                    .children(
                        refs.iter()
                            .map(|r| self.ref_row(r, cx).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
            );
        }
        col.into_any_element()
    }

    fn ref_row(&self, r: &DetailRef, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let item = self.snapshot.find(&r.id);
        let state = item.map(|i| i.state.as_str()).unwrap_or("open");
        let blocked = self.snapshot.blocked.contains(&r.id);
        let (icon, color) = icons::status(state, blocked, cx);
        let closed = model::is_closed(state);
        let id = r.id.clone();
        h_flex()
            .id(SharedString::from(format!("ref-{}", r.id)))
            .h(u(30.))
            .px_2()
            .gap_2()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .text_sm()
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .child(icon.small().text_color(color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(closed, |d| d.text_color(theme.muted_foreground))
                    .child(r.title.clone().unwrap_or_else(|| "(unknown bone)".into())),
            )
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(r.id.clone()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.navigate_to(&id, cx)))
    }

    fn render_activity(
        &self,
        d: &DetailItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let feed = v_flex()
            .gap_4()
            .children(d.comments.iter().enumerate().map(|(i, c)| {
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(Avatar::new().name(c.author.clone()).small())
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .items_baseline()
                                    .child(div().text_sm().font_semibold().child(c.author.clone()))
                                    .child(
                                        div()
                                            .id(("comment-ts", i))
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(relative_ts(c.created_at_us))
                                            .tooltip({
                                                let full = format_ts(c.created_at_us);
                                                move |window, cx| {
                                                    gpui_kit::component::tooltip::Tooltip::new(
                                                        full.clone(),
                                                    )
                                                    .build(window, cx)
                                                }
                                            }),
                                    ),
                            )
                            .child(
                                TextView::markdown(
                                    SharedString::from(format!("comment-{}-{i}", d.id)),
                                    c.body.clone(),
                                )
                                .selectable(true),
                            ),
                    )
            }));

        let closed = model::is_closed(&d.state);
        let has_text = !self.comment_input.read(cx).value().trim().is_empty();
        let composer = v_flex()
            .gap_2()
            .key_context(COMPOSER_CONTEXT)
            .on_action(cx.listener(Self::on_focus_list))
            .child(Textarea::new(&self.comment_input))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("comment-close")
                            .ghost()
                            .small()
                            .label(match (closed, has_text) {
                                (false, true) => "Close with comment",
                                (false, false) => "Close",
                                (true, true) => "Reopen with comment",
                                (true, false) => "Reopen",
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_comment(true, window, cx)
                            })),
                    )
                    .child(
                        Button::new("comment-send")
                            .primary()
                            .small()
                            .label("Comment")
                            .disabled(!has_text)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit_comment(false, window, cx)
                            })),
                    ),
            );
        let _ = window;

        v_flex()
            .gap_3()
            .child(section_title(
                "Activity",
                Some(d.comments.len()).filter(|n| *n > 0),
                &theme,
            ))
            .child(feed)
            .child(composer)
    }
}

fn section_title(
    title: &'static str,
    count: Option<usize>,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    h_flex()
        .gap_2()
        .items_center()
        .pb_1()
        .border_b_1()
        .border_color(theme.border)
        .child(div().text_sm().font_semibold().child(title))
        .when_some(count, |d, n| {
            d.child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(n.to_string()),
            )
        })
}

fn muted_text(text: &'static str, theme: &gpui_kit::component::Theme) -> AnyElement {
    div()
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
