//! The window's root view: holds the open project's [`BonesApp`], swaps it
//! when another project is opened, and shows a welcome screen when none is.

use crate::actions::Ctx;
use crate::app::{BonesApp, OpenFolder, ProjectEvent, StartOptions};
use crate::icons::Lucide;
use crate::model::find_project_root;
use crate::settings::{self, Settings};
use crate::theme;
use crate::theme::u;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    notification::Notification,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};

pub struct Shell {
    agent: String,
    no_semantic: bool,
    app: Option<Entity<BonesApp>>,
    focus: FocusHandle,
    _sub: Option<Subscription>,
    _appearance: Subscription,
}

impl Shell {
    pub fn new(
        agent: String,
        root: Option<PathBuf>,
        start: StartOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // With a window, the system appearance can be read for real.
        theme::apply(start.appearance, Some(window), cx);
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::system_changed(window, cx);
            cx.notify();
        });
        let mut this = Self {
            agent,
            no_semantic: start.no_semantic,
            app: None,
            focus: cx.focus_handle(),
            _sub: None,
            _appearance: appearance,
        };
        match root {
            Some(root) => this.set_project(root, start, window, cx),
            None => {
                this.focus.focus(window, cx);
                window.set_window_title("bones");
            }
        }
        this
    }

    fn set_project(
        &mut self,
        root: PathBuf,
        start: StartOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ctx = Ctx {
            db_path: root.join(".bones/bones.db"),
            project_root: root.clone(),
            agent: self.agent.clone(),
        };
        let app = cx.new(|cx| BonesApp::new(ctx, start, window, cx));
        self._sub = Some(cx.subscribe_in(&app, window, Self::on_project_event));
        self.app = Some(app);
        window.set_window_title(&format!("bones — {}", settings::project_name(&root)));
        Settings::update(cx, |s| s.push_recent(&root));
        cx.notify();
    }

    fn on_project_event(
        &mut self,
        _: &Entity<BonesApp>,
        ev: &ProjectEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ev {
            ProjectEvent::Open(path) => self.open(path, window, cx),
            ProjectEvent::Browse => self.browse(window, cx),
        }
    }

    /// Open the project holding `path` (it or an ancestor has `.bones/`).
    pub fn open(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = find_project_root(path) else {
            window.push_notification(
                Notification::error(format!(
                    "No bones project in {} (run `bn init` there first)",
                    settings::display_path(path)
                )),
                cx,
            );
            return;
        };
        let current = self
            .app
            .as_ref()
            .map(|a| a.read(cx).project_root().to_path_buf());
        if current.as_deref() == Some(root.as_path()) {
            return;
        }
        let start = StartOptions {
            no_semantic: self.no_semantic,
            ..Default::default()
        };
        self.set_project(root, start, window, cx);
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open project".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = picked.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(p) = paths.first() {
                        this.open(p, window, cx);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
                Ok(Err(e)) => window.push_notification(
                    Notification::error(format!("Could not open the folder picker: {e:#}")),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn render_welcome(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let recent = Settings::get(cx).recent_projects();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .size(u(56.))
                    .rounded(theme.radius_lg)
                    .bg(theme.blue)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(Lucide::Bone).size(u(30.)).text_color(white())),
            )
            .child(
                div()
                    .text_xl()
                    .font_semibold()
                    .child("Open a bones project"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Pick a folder that has a .bones directory, or one inside it."),
            )
            .child(
                Button::new("welcome-open")
                    .primary()
                    .icon(Lucide::FolderOpen)
                    .label("Open folder…")
                    .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx))),
            )
            .when(!recent.is_empty(), |d| {
                d.child(
                    v_flex()
                        .mt_4()
                        .w(u(420.))
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(theme.muted_foreground)
                                .child("Recent"),
                        )
                        .children(recent.into_iter().enumerate().map(|(i, p)| {
                            let path = p.clone();
                            Button::new(("welcome-recent", i))
                                .ghost()
                                .w_full()
                                .child(
                                    gpui_kit::component::h_flex()
                                        .w_full()
                                        .gap_2()
                                        .child(Icon::new(Lucide::Folder).small())
                                        .child(settings::project_name(&p))
                                        .child(div().flex_1())
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme.muted_foreground)
                                                .child(settings::display_path(&p)),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open(&path, window, cx)
                                }))
                        })),
                )
            })
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        div()
            .size_full()
            .track_focus(&self.focus)
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.browse(window, cx)))
            .map(|d| match &self.app {
                Some(app) => d.child(app.clone()),
                None => d.child(self.render_welcome(cx)),
            })
    }
}

#[cfg(test)]
impl Shell {
    pub(crate) fn test_root(&self, cx: &App) -> Option<PathBuf> {
        self.app
            .as_ref()
            .map(|a| a.read(cx).project_root().to_path_buf())
    }
    pub(crate) fn test_app(&self) -> Option<Entity<BonesApp>> {
        self.app.clone()
    }
}
