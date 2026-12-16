//! Icons: the GPUI Kit defaults plus the Lucide icons this app needs, and
//! the mapping from bone state / kind / urgency to an icon and color.

use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::{App, AssetSource, Hsla, Result, SharedString};
use std::borrow::Cow;

pub use gpui_kit::assets::IconName as Lucide;

gpui_kit::assets::icon_assets!(
    pub ExtraIcons,
    [
        Archive,
        ArrowUp,
        ArrowUpDown,
        ChevronsUpDown,
        Bone,
        Bug,
        Circle,
        CircleDashed,
        CircleDot,
        Clock,
        CornerDownRight,
        Flag,
        Flame,
        Folder,
        FolderOpen,
        Hash,
        Keyboard,
        Layers,
        Link,
        List,
        ListTodo,
        ListTree,
        Lock,
        MessageSquare,
        OctagonAlert,
        PanelRight,
        Pencil,
        Ruler,
        Scan,
        SlidersHorizontal,
        SquarePen,
        Tag,
        Trash,
        Target,
        Unlink,
        Users,
        Workflow,
        X
    ]
);

/// Default component icons plus [`ExtraIcons`].
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

/// The status icon for a lifecycle state, with its color.
pub fn status(state: &str, blocked: bool, cx: &App) -> (Icon, Hsla) {
    let t = cx.theme();
    match state {
        "doing" => (Icon::new(Lucide::CircleDot), t.yellow),
        "done" => (Icon::new(IconName::CircleCheck), t.green),
        "archived" => (Icon::new(Lucide::Archive), t.muted_foreground),
        _ if blocked => (Icon::new(Lucide::Lock), t.red),
        _ => (Icon::new(Lucide::Circle), t.muted_foreground),
    }
}

/// The one icon a list row shows. Shape is the kind (task: circle family,
/// goal: flag, bug: bug); color is the state. Blocked and archived bones show
/// a lock or an archive box whatever their kind.
pub fn row(state: &str, kind: &str, blocked: bool, cx: &App) -> (Icon, Hsla) {
    let t = cx.theme();
    let shape = match kind {
        "goal" => Lucide::Flag,
        "bug" => Lucide::Bug,
        _ => return status(state, blocked, cx),
    };
    let color = match state {
        "archived" => return status(state, blocked, cx),
        _ if blocked && state != "done" => return status(state, blocked, cx),
        "doing" => t.yellow,
        "done" => t.green,
        // At rest, goals and bugs keep their own color so they stand out.
        _ if kind == "goal" => t.magenta,
        _ => t.red,
    };
    (Icon::new(shape), color)
}

pub fn status_label(state: &str) -> &'static str {
    match state {
        "open" => "Open",
        "doing" => "In progress",
        "done" => "Done",
        "archived" => "Archived",
        _ => "Unknown",
    }
}

/// Goals and bugs get a kind icon; plain tasks do not, to keep rows quiet.
pub fn kind(kind: &str, cx: &App) -> Option<(Icon, Hsla)> {
    let t = cx.theme();
    match kind {
        "bug" => Some((Icon::new(Lucide::Bug), t.red)),
        "goal" => Some((Icon::new(Lucide::Flag), t.magenta)),
        _ => None,
    }
}

pub fn urgency(urgency: &str, cx: &App) -> (Icon, Hsla) {
    let t = cx.theme();
    match urgency {
        "urgent" => (Icon::new(Lucide::Flame), t.red),
        "punt" => (Icon::new(IconName::ArrowDown), t.muted_foreground),
        _ => (Icon::new(IconName::Minus), t.muted_foreground),
    }
}

pub fn urgency_label(urgency: &str) -> &'static str {
    match urgency {
        "urgent" => "Urgent",
        "punt" => "Punted",
        _ => "Normal",
    }
}

pub fn size_label(size: Option<&str>) -> String {
    size.map_or_else(|| "No size".to_string(), str::to_uppercase)
}

/// A stable color for a label, from a hash of its name: twelve hues, tuned
/// for the current light or dark theme.
pub fn label_color(label: &str, cx: &App) -> Hsla {
    // FNV-1a: stable across runs and Rust versions.
    let mut h: u32 = 0x811c_9dc5;
    for b in label.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    let hue = (h % 12) as f32 / 12.;
    if cx.theme().is_dark() {
        gpui_kit::hsla(hue, 0.65, 0.70, 1.)
    } else {
        gpui_kit::hsla(hue, 0.60, 0.38, 1.)
    }
}

/// A small label tag in the label's color.
pub fn label_tag(label: &str, cx: &App) -> gpui_kit::component::tag::Tag {
    use gpui_kit::component::Sizable as _;
    let c = label_color(label, cx);
    gpui_kit::component::tag::Tag::custom(c.opacity(0.12), c, c.opacity(0.35)).small()
}
