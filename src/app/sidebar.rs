//! Left sidebar: saved views, kind / priority / label filters with counts.

use super::{BonesApp, ProjectEvent};
use crate::icons;
use crate::icons::Lucide;
use crate::model::{FilterState, View};
use crate::settings::{self, Settings};
use crate::theme;
use crate::theme::u;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _,
    avatar::Avatar,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    sidebar::{Sidebar, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::Path;

/// Labels listed before "Show all".
const LABELS_SHOWN: usize = 8;

/// A sidebar group whose header has a chevron that folds it. Folded groups
/// are remembered in [`Settings`].
fn foldable(
    name: &'static str,
    menu: SidebarMenu,
    this: &WeakEntity<BonesApp>,
    cx: &App,
) -> SidebarGroup<SidebarMenu> {
    let folded = Settings::get(cx).folded_groups.iter().any(|g| g == name);
    let this = this.clone();
    let group = SidebarGroup::new(name).suffix(move |_, _| {
        let this = this.clone();
        Button::new(SharedString::from(format!("fold-{name}")))
            .ghost()
            .xsmall()
            .icon(if folded {
                IconName::ChevronRight
            } else {
                IconName::ChevronDown
            })
            .tooltip(if folded { "Expand" } else { "Collapse" })
            .on_click(move |_, _, cx| {
                Settings::update(cx, |s| {
                    if folded {
                        s.folded_groups.retain(|g| g != name);
                    } else {
                        s.folded_groups.push(name.to_string());
                    }
                });
                let _ = this.update(cx, |_, cx| cx.notify());
            })
    });
    if folded { group } else { group.child(menu) }
}

fn view_icon(view: View) -> Icon {
    match view {
        View::Active => Icon::new(IconName::Inbox),
        View::Ready => Icon::new(Lucide::ListTodo),
        View::Blocked => Icon::new(Lucide::Lock),
        View::Doing => Icon::new(Lucide::CircleDot),
        View::Open => Icon::new(Lucide::CircleDashed),
        View::Done => Icon::new(IconName::CircleCheck),
        View::All => Icon::new(Lucide::Layers),
    }
}

fn count_suffix(n: usize) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, cx| {
        div()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(n.to_string())
            .into_any_element()
    }
}

impl BonesApp {
    pub(super) fn render_sidebar(
        &mut self,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let this = cx.entity().downgrade();
        let snap = &self.snapshot;
        let filter = self.opts.filter.clone();
        let view = self.opts.view;
        // Facet counts are within the current view.
        let count_in = |pred: &dyn Fn(&crate::model::WorkItem) -> bool| {
            snap.items
                .iter()
                .filter(|i| view.includes(i, snap) && pred(i))
                .count()
        };

        let views = SidebarMenu::new().children(View::ALL.iter().map(|&view| {
            let this = this.clone();
            SidebarMenuItem::new(view.label())
                .id(SharedString::from(format!("view-{view:?}")))
                .icon(view_icon(view))
                .active(self.opts.view == view)
                .suffix(count_suffix(snap.count(view)))
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.set_view(view, cx));
                })
        }));

        let filter_item = |id: String,
                           label: String,
                           icon: Icon,
                           count: usize,
                           active: bool,
                           pick: fn(&mut FilterState) -> &mut Option<String>,
                           value: String| {
            let this = this.clone();
            SidebarMenuItem::new(label)
                .id(SharedString::from(id))
                .icon(icon)
                .active(active)
                .suffix(count_suffix(count))
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| this.toggle_filter(pick, &value, cx));
                })
        };

        let kinds = SidebarMenu::new().children(
            [
                ("task", "Tasks", Lucide::Circle),
                ("goal", "Goals", Lucide::Flag),
                ("bug", "Bugs", Lucide::Bug),
            ]
            .into_iter()
            .map(|(k, label, icon)| {
                filter_item(
                    format!("kind-{k}"),
                    label.into(),
                    Icon::new(icon),
                    count_in(&|i| i.kind == k),
                    filter.kind.as_deref() == Some(k),
                    |f| &mut f.kind,
                    k.into(),
                )
            }),
        );

        let priorities = SidebarMenu::new().children(
            [
                ("urgent", "Urgent", Icon::new(Lucide::Flame)),
                ("default", "Normal", Icon::new(IconName::Minus)),
                ("punt", "Punted", Icon::new(IconName::ArrowDown)),
            ]
            .into_iter()
            .map(|(u, label, icon)| {
                filter_item(
                    format!("urgency-{u}"),
                    label.into(),
                    icon,
                    count_in(&|i| i.urgency == u),
                    filter.urgency.as_deref() == Some(u),
                    |f| &mut f.urgency,
                    u.into(),
                )
            }),
        );

        let mut labels: Vec<(String, usize)> = snap
            .all_labels()
            .into_iter()
            .map(|l| {
                let n = count_in(&|i| i.labels.contains(&l));
                (l, n)
            })
            .filter(|(l, n)| *n > 0 || filter.label.as_deref() == Some(l.as_str()))
            .collect();
        // Busiest labels first.
        labels.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let has_labels = !labels.is_empty();
        let total_labels = labels.len();
        if !self.show_all_labels && total_labels > LABELS_SHOWN {
            // Keep the busiest few, plus the active filter wherever it ranks.
            let active = filter.label.clone();
            let mut kept: Vec<_> = labels.iter().take(LABELS_SHOWN).cloned().collect();
            if let Some(a) = active
                && !kept.iter().any(|(l, _)| *l == a)
                && let Some(hit) = labels.iter().find(|(l, _)| *l == a)
            {
                kept.push(hit.clone());
            }
            labels = kept;
        }
        let labels_menu = SidebarMenu::new().children(labels.into_iter().map(|(l, n)| {
            filter_item(
                format!("label-{l}"),
                l.clone(),
                Icon::new(Lucide::Tag).text_color(icons::label_color(&l, cx)),
                n,
                filter.label.as_deref() == Some(l.as_str()),
                |f| &mut f.label,
                l,
            )
        }));
        let labels_menu = if total_labels > LABELS_SHOWN {
            let show_all = self.show_all_labels;
            labels_menu.child(
                SidebarMenuItem::new(if show_all {
                    "Show fewer".to_string()
                } else {
                    format!("Show all {total_labels} labels")
                })
                .id("labels-more")
                .icon(Icon::new(if show_all {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                }))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_all_labels = !this.show_all_labels;
                    cx.notify();
                })),
            )
        } else {
            labels_menu
        };

        let dark = theme::is_dark(cx);
        let header = {
            let this = this.clone();
            let current = self.ctx.project_root.clone();
            // Collapsed, the sidebar's content is 32px wide: drop the header's
            // padding and let the logo fill it, square with the icons below.
            SidebarHeader::new()
                .when(collapsed, |h| h.p_0())
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .gap_2()
                        .items_center()
                        .when(collapsed, |d| d.justify_center())
                        .child(
                            div()
                                .size(if collapsed {
                                    DefiniteLength::from(px(32.))
                                } else {
                                    DefiniteLength::from(u(30.))
                                })
                                .flex_none()
                                .rounded(theme.radius_lg)
                                .bg(theme.blue)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(Lucide::Bone)
                                        .text_color(gpui_kit::white())
                                        .small(),
                                ),
                        )
                        .when(!collapsed, |d| {
                            d.child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .max_w(u(170.))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_semibold()
                                            .truncate()
                                            .child(self.project_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .truncate()
                                            .text_color(theme.muted_foreground)
                                            .child(settings::short_path(&current, 28)),
                                    ),
                            )
                            .child(
                                Icon::new(Lucide::ChevronsUpDown)
                                    .small()
                                    .flex_none()
                                    .text_color(theme.muted_foreground),
                            )
                        }),
                )
                .dropdown_menu(move |menu, _, cx| project_menu(menu, &this, &current, cx))
        };

        let footer = SidebarFooter::new().child(
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .when(collapsed, |d| d.flex_col())
                .when(!collapsed, |d| {
                    d.child(Avatar::new().name(self.ctx.agent.clone()).small())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .child(self.ctx.agent.clone()),
                        )
                })
                .child(
                    Button::new("collapse-sidebar")
                        .ghost()
                        .small()
                        .icon(IconName::PanelLeft)
                        .tooltip(if collapsed {
                            "Expand sidebar (Ctrl+B)"
                        } else {
                            "Collapse sidebar (Ctrl+B)"
                        })
                        .on_click(
                            cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx)),
                        ),
                )
                .child(
                    Button::new("theme-toggle")
                        .ghost()
                        .small()
                        .icon(if dark { IconName::Sun } else { IconName::Moon })
                        .tooltip(if dark {
                            "Light appearance"
                        } else {
                            "Dark appearance"
                        })
                        .on_click(
                            cx.listener(|this, _, window, cx| this.toggle_appearance(window, cx)),
                        ),
                )
                .child(
                    Button::new("shortcuts")
                        .ghost()
                        .small()
                        .icon(Lucide::Keyboard)
                        .tooltip("Keyboard shortcuts (?)")
                        .on_click(cx.listener(|this, _, window, cx| this.open_help(window, cx))),
                ),
        );

        Sidebar::new("sidebar")
            .when(!collapsed, |s| s.w(theme::zpx(255., cx)))
            .collapsed(collapsed)
            .header(header)
            .footer(footer)
            .child(SidebarGroup::new("Views").child(views))
            .child(foldable("Kind", kinds, &this, cx))
            .child(foldable("Priority", priorities, &this, cx))
            .when(has_labels && !collapsed, |s| {
                s.child(foldable("Labels", labels_menu, &this, cx))
            })
    }
}

/// The project switcher behind the sidebar header.
pub(super) fn project_menu(
    menu: PopupMenu,
    this: &WeakEntity<BonesApp>,
    current: &Path,
    cx: &App,
) -> PopupMenu {
    let emit = |ev: ProjectEvent| {
        let this = this.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let ev = ev.clone();
            let _ = this.update(cx, |_, cx| cx.emit(ev));
        }
    };
    let recent = Settings::get(cx).recent_projects();
    let mut menu = menu.min_w(theme::zpx(300., cx)).label("Recent projects");
    for p in recent {
        let (name, path) = (settings::project_name(&p), settings::display_path(&p));
        menu = menu.item(
            PopupMenuItem::element(move |_, cx| {
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(div().child(name.clone()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(path.clone()),
                    )
            })
            .checked(p == current)
            .on_click(emit(ProjectEvent::Open(p.clone()))),
        );
    }
    let this = this.clone();
    menu.separator()
        .item(
            PopupMenuItem::new("Open folder…")
                .icon(Lucide::FolderOpen)
                .on_click(emit(ProjectEvent::Browse)),
        )
        .item(
            PopupMenuItem::new("Clear recent projects")
                .icon(Lucide::Trash)
                .on_click(move |_, _, cx| {
                    let keep = this
                        .upgrade()
                        .map(|a| a.read(cx).project_root().to_path_buf());
                    Settings::update(cx, |s| {
                        s.recent.clear();
                        s.recent.extend(keep);
                    });
                }),
        )
}
