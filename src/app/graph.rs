//! The graph pane: the view's bones as a dependency graph, blockers left of
//! what they block. Drag or scroll to pan, Ctrl+scroll to zoom.
//!
//! Edges are painted in one canvas under the nodes; nodes are ordinary
//! elements, and only the ones on screen are built.

use super::*;
use crate::graph::{EdgeKind, GraphLayout, NODE_H, NODE_W};
use std::rc::Rc;

/// Below this scale nodes drop their titles.
const TEXT_MIN_SCALE: f32 = 0.45;
const MIN_SCALE: f32 = 0.05;
const MAX_SCALE: f32 = 2.5;
/// Padding around the graph when fitting it, in pixels.
const PAD: f32 = 32.;

/// Pan and zoom state plus the current layout.
pub struct GraphView {
    pub layout: Rc<GraphLayout>,
    /// Screen offset of the layout origin from the pane's top-left corner.
    pan: Point<Pixels>,
    /// Graph scale, before the app's zoom.
    scale: f32,
    /// Where a drag started: mouse position and pan then.
    drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// The pane's bounds in the last frame.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Whether the view has been placed since the graph was first shown.
    placed: bool,
    /// The bone the view last kept in sight.
    followed: Option<String>,
}

impl Default for GraphView {
    fn default() -> Self {
        Self {
            layout: Rc::default(),
            pan: Point::default(),
            scale: 1.,
            drag: None,
            bounds: Rc::default(),
            placed: false,
            followed: None,
        }
    }
}

impl GraphView {
    /// Fit the whole graph in the pane. With `cap`, do not shrink below a
    /// readable size; center on node `focus` instead.
    fn fit(&mut self, cap: bool, focus: usize, zoom: f32) {
        let size = self.bounds.get().size;
        let (w, h) = (self.layout.width, self.layout.height);
        let fit = ((f32::from(size.width) - 2. * PAD) / w)
            .min((f32::from(size.height) - 2. * PAD) / h)
            / zoom;
        if cap && fit < 0.6 {
            self.scale = 0.9;
            self.center_on(focus, zoom);
            return;
        }
        self.scale = fit.clamp(MIN_SCALE, 1.);
        let s = self.scale * zoom;
        self.pan = point(
            (size.width - px(w * s)) / 2.,
            (size.height - px(h * s)) / 2.,
        );
    }

    /// Center node `ix` if none of it is on screen.
    fn reveal(&mut self, ix: usize, zoom: f32) {
        let s = self.scale * zoom;
        let n = &self.layout.nodes[ix];
        let size = self.bounds.get().size;
        let (x, y) = (self.pan.x + px(n.x * s), self.pan.y + px(n.y * s));
        let off = x + px(NODE_W * s) < px(0.)
            || y + px(NODE_H * s) < px(0.)
            || x > size.width
            || y > size.height;
        if off {
            self.center_on(ix, zoom);
        }
    }

    fn center_on(&mut self, ix: usize, zoom: f32) {
        let s = self.scale * zoom;
        let n = &self.layout.nodes[ix];
        let size = self.bounds.get().size;
        self.pan = point(
            size.width / 2. - px((n.x + NODE_W / 2.) * s),
            size.height / 2. - px((n.y + NODE_H / 2.) * s),
        );
    }

    /// Zoom by `factor`, keeping the layout point under `anchor` (pane
    /// coordinates) still.
    fn zoom_at(&mut self, factor: f32, anchor: Point<Pixels>) {
        let next = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let k = next / self.scale;
        self.pan = point(
            anchor.x - (anchor.x - self.pan.x) * k,
            anchor.y - (anchor.y - self.pan.y) * k,
        );
        self.scale = next;
    }
}

impl BonesApp {
    /// Rebuild the layout from the view's bones, ignoring folded rows.
    pub(super) fn relayout_graph(&mut self, all: &[Row]) {
        let ids: Vec<String> = all
            .iter()
            .filter_map(|r| match r {
                Row::Bone { item, .. } => Some(item.item_id.clone()),
                Row::DoneDivider => None,
            })
            .collect();
        self.graph.layout = Rc::new(crate::graph::layout(
            &ids,
            &self.snapshot.blocker_map,
            &self.snapshot.related,
        ));
    }

    pub(crate) fn set_graph_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.graph_mode == on {
            return;
        }
        self.graph_mode = on;
        Settings::update(cx, |s| s.graph = on);
        self.graph.placed = false;
        self.recompute(cx);
    }

    pub(crate) fn fit_graph(&mut self, cx: &mut Context<Self>) {
        self.graph.fit(false, 0, theme::zoom(cx));
        cx.notify();
    }

    pub(super) fn render_graph(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.graph.layout.nodes.is_empty() {
            return self.render_graph_empty(cx).into_any_element();
        }
        let theme = cx.theme().clone();
        let zoom = theme::zoom(cx);
        let bounds = self.graph.bounds.get();
        let ready = bounds.size.width > px(0.);
        let selected = self.selected_id();
        let sel_ix = selected
            .as_deref()
            .and_then(|id| self.graph.layout.index_of(id));

        if ready && !self.graph.placed {
            self.graph.placed = true;
            // Too big to fit: start at the selected bone, else the first
            // one in list order.
            let first = self.rows.iter().find_map(|r| match &r.row {
                Row::Bone { item, .. } => self.graph.layout.index_of(&item.item_id),
                Row::DoneDivider => None,
            });
            let focus = sel_ix.or(first).unwrap_or(0);
            self.graph.fit(true, focus, zoom);
            if let Some(ix) = sel_ix {
                self.graph.reveal(ix, zoom);
            }
            self.graph.followed = selected.clone();
        } else if ready && self.graph.followed != selected {
            // Keyboard moves (and links followed) keep the bone in sight.
            self.graph.followed = selected.clone();
            if let Some(ix) = sel_ix {
                self.graph.reveal(ix, zoom);
            }
        }

        let layout = self.graph.layout.clone();
        let s = self.graph.scale * zoom;
        let pan = self.graph.pan;
        let size = bounds.size;
        let to_screen = move |x: f32, y: f32| point(pan.x + px(x * s), pan.y + px(y * s));
        let visible = |x: f32, y: f32, w: f32, h: f32| {
            let p = to_screen(x, y);
            p.x + px(w * s) >= px(0.)
                && p.y + px(h * s) >= px(0.)
                && p.x <= size.width
                && p.y <= size.height
        };

        let edges = {
            let layout = layout.clone();
            let cell = self.graph.bounds.clone();
            let colors = EdgeColors {
                normal: theme.muted_foreground.opacity(0.45),
                related: theme.muted_foreground.opacity(0.4),
                upstream: theme.red,
                downstream: theme.blue,
                related_hot: theme.magenta,
            };
            canvas(
                move |b, window, _| {
                    // The pane moved or resized: draw again so culling and
                    // placement use the new size.
                    if cell.replace(b) != b {
                        window.refresh();
                    }
                },
                move |b, (), window, _| {
                    paint_edges(&layout, b, pan, s, sel_ix, &colors, window);
                },
            )
            .absolute()
            .size_full()
        };

        let blocked = &self.snapshot.blocked;
        let show_text = s >= TEXT_MIN_SCALE;
        let mut nodes = Vec::new();
        for (ix, n) in layout.nodes.iter().enumerate() {
            if !visible(n.x, n.y, NODE_W, NODE_H) {
                continue;
            }
            let Some(item) = self.snapshot.find(&n.id) else {
                continue;
            };
            let p = to_screen(n.x, n.y);
            let is_sel = sel_ix == Some(ix);
            let closed = model::is_closed(&item.state);
            let (icon, color) =
                icons::row(&item.state, &item.kind, blocked.contains(&item.item_id), cx);
            let id = n.id.clone();
            let id2 = n.id.clone();
            let title_color = if closed || item.urgency == "punt" {
                theme.muted_foreground
            } else {
                theme.foreground
            };
            nodes.push(
                h_flex()
                    .id(("graph-node", ix))
                    .absolute()
                    .left(p.x)
                    .top(p.y)
                    .w(px(NODE_W * s))
                    .h(px(NODE_H * s))
                    .px(px(10. * s))
                    .gap(px(8. * s))
                    .items_center()
                    .rounded(px(6. * s))
                    .border(px(if is_sel { 2. } else { 1. }))
                    .border_color(if is_sel { theme.ring } else { theme.border })
                    .bg(if is_sel {
                        theme.list_active
                    } else if closed {
                        theme.secondary
                    } else {
                        theme.background
                    })
                    .when(!is_sel, |d| d.hover(|st| st.bg(theme.list_hover)))
                    .cursor_pointer()
                    .text_size(px(13. * s))
                    .child(icon.size(px(14. * s)).text_color(color).flex_none())
                    .when(show_text, |d| {
                        d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(title_color)
                                .when(item.kind == "goal", |d| d.font_semibold())
                                .child(item.title.clone()),
                        )
                    })
                    .when(show_text && item.urgency == "urgent" && !closed, |d| {
                        let (u, c) = icons::urgency(&item.urgency, cx);
                        d.child(u.size(px(12. * s)).text_color(c).flex_none())
                    })
                    .tooltip({
                        let tip = format!("{} · {}", item.item_id, item.title);
                        move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                .build(window, cx)
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.list_focus.focus(window, cx);
                            this.graph.followed = Some(id.clone());
                            this.select_id(&id, true, cx);
                            if ev.click_count == 2 {
                                this.set_show_details(true, cx);
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.list_focus.focus(window, cx);
                            this.graph.followed = Some(id2.clone());
                            this.select_id(&id2, true, cx);
                        }),
                    ),
            );
        }
        let _ = window;

        div()
            .id("graph")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(theme.secondary.opacity(0.25))
            .child(edges)
            .children(nodes)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    this.list_focus.focus(window, cx);
                    this.graph.drag = Some((ev.position, this.graph.pan));
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some((start, pan)) = this.graph.drag {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.graph.drag = None;
                        return;
                    }
                    this.graph.pan = pan + (ev.position - start);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.graph.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.graph.drag = None),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                let d = ev.delta.pixel_delta(px(20.));
                if ev.modifiers.control || ev.modifiers.platform {
                    let anchor = ev.position - this.graph.bounds.get().origin;
                    this.graph.zoom_at((f32::from(d.y) * 0.004).exp(), anchor);
                } else {
                    this.graph.pan += d;
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_graph_empty(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let (title, hint) = if self.rows.is_empty() {
            ("Nothing here", "No bones match this view and filters.")
        } else {
            (
                "No links here",
                "None of these bones blocks or relates to another in this view.",
            )
        };
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(
                Icon::new(Lucide::Workflow)
                    .size(theme::u(40.))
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
}

struct EdgeColors {
    normal: Hsla,
    related: Hsla,
    /// Edges into the selected bone, from its blockers.
    upstream: Hsla,
    /// Edges out of the selected bone, to what it blocks.
    downstream: Hsla,
    related_hot: Hsla,
}

/// Paint every edge that touches the pane, grouped into one path per color.
fn paint_edges(
    layout: &GraphLayout,
    bounds: Bounds<Pixels>,
    pan: Point<Pixels>,
    s: f32,
    selected: Option<usize>,
    colors: &EdgeColors,
    window: &mut Window,
) {
    let origin = bounds.origin + pan;
    let at = |(x, y): (f32, f32)| point(origin.x + px(x * s), origin.y + px(y * s));
    let width = px((1.25 * s).clamp(0.75, 2.));
    let hot_width = px((2. * s).clamp(1.25, 3.));
    let dash = [px(5. * s), px(4. * s)];

    // Buckets: (stroke, arrowheads, color).
    let mut normal = (PathBuilder::stroke(width), PathBuilder::fill(), 0);
    let mut related = (
        PathBuilder::stroke(width).dash_array(&dash),
        PathBuilder::fill(),
        0,
    );
    let mut up = (PathBuilder::stroke(hot_width), PathBuilder::fill(), 0);
    let mut down = (PathBuilder::stroke(hot_width), PathBuilder::fill(), 0);
    let mut rel_hot = (
        PathBuilder::stroke(hot_width).dash_array(&dash),
        PathBuilder::fill(),
        0,
    );

    for e in &layout.edges {
        // Cull edges whose bounding box misses the pane.
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in &e.points {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let (a, b) = (at((x0, y0)), at((x1, y1)));
        if b.x < bounds.left()
            || b.y < bounds.top()
            || a.x > bounds.right()
            || a.y > bounds.bottom()
        {
            continue;
        }
        let bucket = match (e.kind, selected) {
            (EdgeKind::Blocks, Some(s)) if e.to == s => &mut up,
            (EdgeKind::Blocks, Some(s)) if e.from == s => &mut down,
            (EdgeKind::Blocks, _) => &mut normal,
            (EdgeKind::Related, Some(s)) if e.from == s || e.to == s => &mut rel_hot,
            (EdgeKind::Related, _) => &mut related,
        };
        let pts: Vec<Point<Pixels>> = e.points.iter().map(|&p| at(p)).collect();
        bucket.0.move_to(pts[0]);
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            let dx = (q.x - p.x) / 2.;
            bucket
                .0
                .cubic_bezier_to(q, point(p.x + dx, p.y), point(q.x - dx, q.y));
        }
        bucket.2 += 1;
        if e.kind == EdgeKind::Blocks {
            let tip = *pts.last().unwrap();
            let (l, h) = (px((7. * s).max(4.)), px((4. * s).max(2.5)));
            bucket.1.add_polygon(
                &[
                    point(tip.x - l, tip.y - h),
                    tip,
                    point(tip.x - l, tip.y + h),
                ],
                true,
            );
        }
    }
    // Only `blocks` edges have arrowheads.
    for ((stroke, heads, n), color, arrows) in [
        (normal, colors.normal, true),
        (related, colors.related, false),
        (up, colors.upstream, true),
        (down, colors.downstream, true),
        (rel_hot, colors.related_hot, false),
    ] {
        if n == 0 {
            continue;
        }
        if let Ok(path) = stroke.build() {
            window.paint_path(path, color);
        }
        if arrows && let Ok(path) = heads.build() {
            window.paint_path(path, color);
        }
    }
}
