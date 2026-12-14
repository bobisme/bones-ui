//! Theme setup: follow the system appearance unless the user picked one,
//! then tune GPUI Kit's defaults toward a denser desktop look.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Global, Window, px};

/// Which appearance to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// The appearance the user chose, so system changes are followed only
/// while it is [`Appearance::System`].
struct Choice(Appearance);
impl Global for Choice {}

pub fn apply(appearance: Appearance, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(Choice(appearance));
    match appearance {
        Appearance::System => Theme::sync_system_appearance(window, cx),
        Appearance::Light => Theme::change(ThemeMode::Light, window, cx),
        Appearance::Dark => Theme::change(ThemeMode::Dark, window, cx),
    }
    tune(cx);
}

pub fn is_dark(cx: &App) -> bool {
    Theme::global(cx).is_dark()
}

fn tune(cx: &mut App) {
    Theme::update(cx, |t| {
        // Desktop density: 14px body text instead of the web-sized default.
        t.font_size = px(14.);
        t.mono_font_size = px(12.5);
        t.radius = px(6.);
        t.radius_lg = px(8.);
        // A blue accent for selection, like native list views.
        let accent = t.colors.blue;
        let dark = t.is_dark();
        t.colors.list_active = accent.opacity(if dark { 0.22 } else { 0.14 });
        t.colors.list_active_border = accent;
        t.colors.sidebar_accent = accent.opacity(if dark { 0.20 } else { 0.12 });
        t.colors.ring = accent;
        // Dim the window behind dialogs enough to tell them apart: dialogs
        // share the window's background color.
        t.colors.overlay = gpui_kit::black().opacity(if dark { 0.55 } else { 0.25 });
    });
}

/// Re-read the system appearance, unless the user picked light or dark.
pub fn system_changed(window: &mut Window, cx: &mut App) {
    if cx
        .try_global::<Choice>()
        .is_none_or(|c| c.0 == Appearance::System)
    {
        apply(Appearance::System, Some(window), cx);
    }
}

/// Switch between light and dark; stops following the system.
pub fn toggle(window: &mut Window, cx: &mut App) {
    let next = if is_dark(cx) {
        Appearance::Light
    } else {
        Appearance::Dark
    };
    apply(next, Some(window), cx);
}
