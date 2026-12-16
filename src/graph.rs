//! Layout for the dependency graph: a layered (Sugiyama-style) drawing of
//! the bones a view shows.
//!
//! `blocks` links set the layers, blockers left of what they block. Each
//! connected group of bones is laid out on its own, then the groups are
//! packed into shelves. Bones with no link inside the view are left out; the
//! caller says how many.
//!
//! Steps for each group:
//! 1. Break any cycle by reversing DFS back edges (bones should not have
//!    cycles, but the data allows them).
//! 2. Layer by longest path from the sources.
//! 3. Split edges that span several layers with dummy nodes, so they bend
//!    around bones instead of crossing them.
//! 4. Order each layer by barycenter sweeps, keeping the order with the
//!    fewest crossings.
//! 5. Place each layer vertically: every node wants the mean height of its
//!    neighbors; an isotonic regression (pool adjacent violators) finds the
//!    closest placement that keeps the order and the minimum gaps.
//!
//! All sizes are in pixels at 100% scale.

use std::collections::{HashMap, HashSet};

pub const NODE_W: f32 = 240.;
pub const NODE_H: f32 = 40.;
const COL_GAP: f32 = 90.;
const ROW_GAP: f32 = 14.;
/// Height a dummy node reserves for an edge passing through a layer.
const DUMMY_H: f32 = 6.;
const GROUP_GAP: f32 = 56.;
const SWEEPS: usize = 12;
const PLACE_PASSES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    /// `from` blocks `to`.
    Blocks,
    Related,
}

#[derive(Debug, Clone)]
pub struct GraphNode {
    pub id: String,
    /// Top-left corner.
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone)]
pub struct GraphEdge {
    pub kind: EdgeKind,
    /// Indices into [`GraphLayout::nodes`].
    pub from: usize,
    pub to: usize,
    /// Polyline from `from` to `to`; draw smooth curves through it with
    /// horizontal tangents at every point.
    pub points: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, Default)]
pub struct GraphLayout {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub width: f32,
    pub height: f32,
    /// Bones in the view with no link to another bone in it.
    pub unlinked: usize,
}

impl GraphLayout {
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }
}

/// Lay out `ids` (in the list's order, which breaks ties). `blockers` maps a
/// bone to the bones that block it; `related` holds unordered pairs.
pub fn layout(
    ids: &[String],
    blockers: &HashMap<String, Vec<String>>,
    related: &[(String, String)],
) -> GraphLayout {
    let index: HashMap<&str, usize> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    // Edges between bones in the view, deduplicated.
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for (blocked, bs) in blockers {
        let Some(&t) = index.get(blocked.as_str()) else {
            continue;
        };
        for b in bs {
            if let Some(&f) = index.get(b.as_str())
                && f != t
            {
                blocks.push((f, t));
            }
        }
    }
    blocks.sort_unstable();
    blocks.dedup();
    let block_pairs: HashSet<(usize, usize)> =
        blocks.iter().map(|&(a, b)| (a.min(b), a.max(b))).collect();
    let mut rel: Vec<(usize, usize)> = related
        .iter()
        .filter_map(|(a, b)| {
            let (a, b) = (*index.get(a.as_str())?, *index.get(b.as_str())?);
            (a != b).then_some((a.min(b), a.max(b)))
        })
        .filter(|p| !block_pairs.contains(p))
        .collect();
    rel.sort_unstable();
    rel.dedup();

    // Connected groups (union-find over both kinds of edge).
    let n = ids.len();
    let mut uf: Vec<usize> = (0..n).collect();
    fn find(uf: &mut [usize], mut x: usize) -> usize {
        while uf[x] != x {
            uf[x] = uf[uf[x]];
            x = uf[x];
        }
        x
    }
    let mut linked = vec![false; n];
    for &(a, b) in blocks.iter().chain(&rel) {
        linked[a] = true;
        linked[b] = true;
        let (ra, rb) = (find(&mut uf, a), find(&mut uf, b));
        if ra != rb {
            uf[ra.max(rb)] = ra.min(rb);
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for v in (0..n).filter(|&v| linked[v]) {
        let r = find(&mut uf, v);
        groups.entry(r).or_default().push(v);
    }
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    // Biggest first; ties by list order.
    groups.sort_by_key(|g| (std::cmp::Reverse(g.len()), g[0]));

    let mut out = GraphLayout {
        unlinked: linked.iter().filter(|l| !**l).count(),
        ..Default::default()
    };
    let mut boxes = Vec::new();
    for g in &groups {
        let set: HashSet<usize> = g.iter().copied().collect();
        let gb: Vec<_> = blocks
            .iter()
            .copied()
            .filter(|(a, _)| set.contains(a))
            .collect();
        let gr: Vec<_> = rel
            .iter()
            .copied()
            .filter(|(a, _)| set.contains(a))
            .collect();
        boxes.push(layout_group(g, &gb, &gr));
    }

    // Shelf packing: tallest groups first, rows no wider than the widest
    // group or a roughly 16:10 box, whichever is wider.
    let area: f32 = boxes
        .iter()
        .map(|b| (b.w + GROUP_GAP) * (b.h + GROUP_GAP))
        .sum();
    let widest = boxes.iter().map(|b| b.w).fold(0., f32::max);
    let shelf_w = widest.max((area * 1.6).sqrt());
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| {
        boxes[b]
            .h
            .total_cmp(&boxes[a].h)
            .then(groups[a][0].cmp(&groups[b][0]))
    });
    let (mut x, mut y, mut shelf_h) = (0f32, 0f32, 0f32);
    for gi in order {
        let b = &boxes[gi];
        if x > 0. && x + b.w > shelf_w {
            x = 0.;
            y += shelf_h + GROUP_GAP;
            shelf_h = 0.;
        }
        let base = out.nodes.len();
        let local: HashMap<usize, usize> = b
            .nodes
            .iter()
            .enumerate()
            .map(|(i, (v, _, _))| (*v, base + i))
            .collect();
        for &(v, nx, ny) in &b.nodes {
            out.nodes.push(GraphNode {
                id: ids[v].clone(),
                x: x + nx,
                y: y + ny,
            });
        }
        for e in &b.edges {
            out.edges.push(GraphEdge {
                kind: e.kind,
                from: local[&e.from],
                to: local[&e.to],
                points: e.points.iter().map(|&(px, py)| (x + px, y + py)).collect(),
            });
        }
        out.width = out.width.max(x + b.w);
        out.height = out.height.max(y + b.h);
        shelf_h = shelf_h.max(b.h);
        x += b.w + GROUP_GAP;
    }
    out
}

/// One laid-out group, in its own coordinates. Node entries are
/// (bone index, x, y); edge endpoints are bone indices.
struct GroupBox {
    nodes: Vec<(usize, f32, f32)>,
    edges: Vec<GraphEdge>,
    w: f32,
    h: f32,
}

fn layout_group(members: &[usize], blocks: &[(usize, usize)], rel: &[(usize, usize)]) -> GroupBox {
    // Local indices 0..m in list order.
    let m = members.len();
    let loc: HashMap<usize, usize> = members.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    let edges: Vec<(usize, usize)> = blocks.iter().map(|(a, b)| (loc[a], loc[b])).collect();
    let rel: Vec<(usize, usize)> = rel.iter().map(|(a, b)| (loc[a], loc[b])).collect();

    // 1. Break cycles: reverse DFS back edges.
    let mut out_adj = vec![Vec::new(); m];
    for (ei, &(a, b)) in edges.iter().enumerate() {
        out_adj[a].push((b, ei));
    }
    let mut reversed = vec![false; edges.len()];
    let mut mark = vec![0u8; m]; // 0 new, 1 on stack, 2 done
    for s in 0..m {
        if mark[s] != 0 {
            continue;
        }
        let mut stack = vec![(s, 0usize)];
        mark[s] = 1;
        while let Some((v, i)) = stack.pop() {
            if let Some(&(w, ei)) = out_adj[v].get(i) {
                stack.push((v, i + 1));
                match mark[w] {
                    0 => {
                        mark[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => reversed[ei] = true,
                    _ => {}
                }
            } else {
                mark[v] = 2;
            }
        }
    }
    let dag: Vec<(usize, usize)> = edges
        .iter()
        .zip(&reversed)
        .map(|(&(a, b), &r)| if r { (b, a) } else { (a, b) })
        .collect();

    // 2. Longest-path layering (Kahn's order).
    let mut layer = vec![0usize; m];
    let mut indeg = vec![0usize; m];
    let mut succ = vec![Vec::new(); m];
    for &(a, b) in &dag {
        indeg[b] += 1;
        succ[a].push(b);
    }
    let mut queue: Vec<usize> = (0..m).filter(|&v| indeg[v] == 0).collect();
    let mut qi = 0;
    while qi < queue.len() {
        let v = queue[qi];
        qi += 1;
        for &w in &succ[v] {
            layer[w] = layer[w].max(layer[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                queue.push(w);
            }
        }
    }
    // Bones joined only by `related` links go in the column after a
    // partner. Repeat so chains of them spread out too.
    let mut placed = vec![false; m];
    for &(a, b) in &dag {
        placed[a] = true;
        placed[b] = true;
    }
    if !placed.iter().any(|p| *p) {
        // A group of related links only: start from its first bone.
        placed[0] = true;
    }
    loop {
        let mut changed = false;
        for &(a, b) in &rel {
            match (placed[a], placed[b]) {
                (true, false) => {
                    layer[b] = layer[a] + 1;
                    placed[b] = true;
                    changed = true;
                }
                (false, true) => {
                    layer[a] = layer[b] + 1;
                    placed[a] = true;
                    changed = true;
                }
                _ => {}
            }
        }
        if !changed {
            break;
        }
    }

    // 3. Dummy nodes. Nodes 0..m are bones, m.. are dummies.
    let mut nlayer = layer.clone();
    let mut chains: Vec<Vec<usize>> = Vec::new(); // per dag edge, node path
    for &(a, b) in &dag {
        let mut chain = vec![a];
        for l in layer[a] + 1..layer[b] {
            chain.push(nlayer.len());
            nlayer.push(l);
        }
        chain.push(b);
        chains.push(chain);
    }
    let total = nlayer.len();
    let is_dummy = |v: usize| v >= m;
    let mut up = vec![Vec::new(); total];
    let mut down = vec![Vec::new(); total];
    for c in &chains {
        for w in c.windows(2) {
            down[w[0]].push(w[1]);
            up[w[1]].push(w[0]);
        }
    }
    // Related links between neighboring columns pull their ends together
    // too; longer ones are drawn but do not steer the layout.
    for &(a, b) in &rel {
        let (l, r) = if layer[a] < layer[b] { (a, b) } else { (b, a) };
        if layer[r] == layer[l] + 1 {
            down[l].push(r);
            up[r].push(l);
        }
    }
    let layers_n = nlayer.iter().max().map_or(0, |l| l + 1);
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); layers_n];
    // Bones in list order; dummies after, in creation order.
    for v in 0..total {
        layers[nlayer[v]].push(v);
    }

    // 4. Crossing reduction.
    let mut pos = vec![0f32; total];
    let set_pos = |layers: &[Vec<usize>], pos: &mut [f32]| {
        for l in layers {
            for (i, &v) in l.iter().enumerate() {
                pos[v] = i as f32;
            }
        }
    };
    set_pos(&layers, &mut pos);
    let mut best = layers.clone();
    let mut best_x = crossings(&layers, &down, &pos);
    for sweep in 0..SWEEPS {
        if best_x == 0 {
            break;
        }
        let downward = sweep % 2 == 0;
        let range: Vec<usize> = if downward {
            (1..layers_n).collect()
        } else {
            (0..layers_n.saturating_sub(1)).rev().collect()
        };
        for li in range {
            let adj = if downward { &up } else { &down };
            let mut keyed: Vec<(f32, usize)> = layers[li]
                .iter()
                .map(|&v| {
                    let ns = &adj[v];
                    let k = if ns.is_empty() {
                        pos[v]
                    } else {
                        ns.iter().map(|&w| pos[w]).sum::<f32>() / ns.len() as f32
                    };
                    (k, v)
                })
                .collect();
            // Stable: ties keep the current order.
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            layers[li] = keyed.into_iter().map(|(_, v)| v).collect();
            for (i, &v) in layers[li].iter().enumerate() {
                pos[v] = i as f32;
            }
        }
        let x = crossings(&layers, &down, &pos);
        if x < best_x {
            best_x = x;
            best = layers.clone();
        }
    }
    let layers = best;

    // 5. Vertical placement (centers).
    let height = |v: usize| if is_dummy(v) { DUMMY_H } else { NODE_H };
    let mut y = vec![0f32; total];
    for l in &layers {
        let mut acc = 0.;
        for (i, &v) in l.iter().enumerate() {
            if i > 0 {
                acc += (height(l[i - 1]) + height(v)) / 2. + ROW_GAP;
            }
            y[v] = acc;
        }
    }
    for pass in 0..PLACE_PASSES {
        let order: Vec<usize> = if pass % 2 == 0 {
            (0..layers_n).collect()
        } else {
            (0..layers_n).rev().collect()
        };
        for li in order {
            let l = &layers[li];
            let want: Vec<f32> = l
                .iter()
                .map(|&v| {
                    let ns: Vec<usize> = up[v].iter().chain(&down[v]).copied().collect();
                    if ns.is_empty() {
                        y[v]
                    } else {
                        ns.iter().map(|&w| y[w]).sum::<f32>() / ns.len() as f32
                    }
                })
                .collect();
            let gaps: Vec<f32> = (1..l.len())
                .map(|i| (height(l[i - 1]) + height(l[i])) / 2. + ROW_GAP)
                .collect();
            for (&v, yy) in l.iter().zip(place(&want, &gaps)) {
                y[v] = yy;
            }
        }
    }
    let top = (0..total)
        .map(|v| y[v] - height(v) / 2.)
        .fold(f32::MAX, f32::min);
    let bottom = (0..total)
        .map(|v| y[v] + height(v) / 2.)
        .fold(f32::MIN, f32::max);
    for v in &mut y {
        *v -= top;
    }

    let col = |l: usize| l as f32 * (NODE_W + COL_GAP);
    let nodes = (0..m)
        .map(|v| (members[v], col(layer[v]), y[v] - NODE_H / 2.))
        .collect();
    let mut out_edges = Vec::new();
    for (ei, chain) in chains.iter().enumerate() {
        let mut pts: Vec<(f32, f32)> = Vec::with_capacity(chain.len());
        for (i, &v) in chain.iter().enumerate() {
            let x = col(nlayer[v]);
            pts.push(if i == 0 {
                (x + NODE_W, y[v])
            } else if i + 1 == chain.len() {
                (x, y[v])
            } else {
                (x + NODE_W / 2., y[v])
            });
        }
        let (mut a, mut b) = dag[ei];
        if reversed[ei] {
            pts.reverse();
            std::mem::swap(&mut a, &mut b);
        }
        out_edges.push(GraphEdge {
            kind: EdgeKind::Blocks,
            from: members[a],
            to: members[b],
            points: pts,
        });
    }
    for &(a, b) in &rel {
        let (la, lb) = (layer[a], layer[b]);
        let points = if la == lb {
            // Same column: a bracket out to the right.
            let x = col(la) + NODE_W;
            vec![(x, y[a]), (x + COL_GAP / 2., (y[a] + y[b]) / 2.), (x, y[b])]
        } else {
            let (l, r) = if la < lb { (a, b) } else { (b, a) };
            vec![(col(layer[l]) + NODE_W, y[l]), (col(layer[r]), y[r])]
        };
        out_edges.push(GraphEdge {
            kind: EdgeKind::Related,
            from: members[a],
            to: members[b],
            points,
        });
    }
    let same_col_rel = rel.iter().any(|&(a, b)| layer[a] == layer[b]);
    GroupBox {
        nodes,
        edges: out_edges,
        w: col(layers_n.saturating_sub(1)) + NODE_W + if same_col_rel { COL_GAP / 2. } else { 0. },
        h: bottom - top,
    }
}

/// Edge crossings between adjacent layers.
fn crossings(layers: &[Vec<usize>], down: &[Vec<usize>], pos: &[f32]) -> usize {
    let mut total = 0;
    for l in layers {
        let mut segs: Vec<(f32, f32)> = l
            .iter()
            .flat_map(|&v| down[v].iter().map(move |&w| (pos[v], pos[w])))
            .collect();
        segs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Count inversions of the second coordinate (O(e²) is fine at the
        // sizes bones reach; a layer pair rarely has more than a few hundred
        // edges).
        for i in 0..segs.len() {
            for j in i + 1..segs.len() {
                if segs[i].0 < segs[j].0 && segs[i].1 > segs[j].1 {
                    total += 1;
                }
            }
        }
    }
    total
}

/// Least-squares placement of ordered points: the `y` closest to `want`
/// with `y[i] - y[i-1] >= gaps[i-1]`. Shift out the gaps, fit a
/// non-decreasing sequence with pool adjacent violators, shift back.
fn place(want: &[f32], gaps: &[f32]) -> Vec<f32> {
    let mut offset = vec![0f32; want.len()];
    for i in 1..want.len() {
        offset[i] = offset[i - 1] + gaps[i - 1];
    }
    // Blocks of (mean, count).
    let mut blocks: Vec<(f32, usize)> = Vec::with_capacity(want.len());
    for (w, o) in want.iter().zip(&offset) {
        blocks.push((w - o, 1));
        while blocks.len() > 1 {
            let (m2, c2) = blocks[blocks.len() - 1];
            let (m1, c1) = blocks[blocks.len() - 2];
            if m1 <= m2 {
                break;
            }
            blocks.pop();
            let c = c1 + c2;
            *blocks.last_mut().unwrap() = ((m1 * c1 as f32 + m2 * c2 as f32) / c as f32, c);
        }
    }
    let mut out = Vec::with_capacity(want.len());
    for (m, c) in blocks {
        for _ in 0..c {
            out.push(m + offset[out.len()]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("bn-{i}")).collect()
    }

    fn blockers(pairs: &[(usize, usize)]) -> HashMap<String, Vec<String>> {
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for &(blocker, blocked) in pairs {
            m.entry(format!("bn-{blocked}"))
                .or_default()
                .push(format!("bn-{blocker}"));
        }
        m
    }

    fn node(g: &GraphLayout, i: usize) -> &GraphNode {
        &g.nodes[g.index_of(&format!("bn-{i}")).unwrap()]
    }

    #[test]
    fn blockers_sit_left_of_what_they_block() {
        // 0 → 1 → 2, and 0 → 2.
        let g = layout(&ids(3), &blockers(&[(0, 1), (1, 2), (0, 2)]), &[]);
        assert_eq!(g.nodes.len(), 3);
        assert!(node(&g, 0).x < node(&g, 1).x);
        assert!(node(&g, 1).x < node(&g, 2).x);
        assert_eq!(g.edges.len(), 3);
        // The long edge bends through a dummy point in the middle layer.
        let long = g
            .edges
            .iter()
            .find(|e| e.points.len() == 3)
            .expect("long edge");
        assert_eq!(g.nodes[long.from].id, "bn-0");
        assert_eq!(g.nodes[long.to].id, "bn-2");
    }

    #[test]
    fn unlinked_bones_are_left_out_and_counted() {
        let g = layout(&ids(4), &blockers(&[(0, 1)]), &[]);
        assert_eq!(g.nodes.len(), 2);
        assert_eq!(g.unlinked, 2);
    }

    #[test]
    fn blockers_outside_the_view_are_ignored() {
        let mut b = blockers(&[(0, 1)]);
        b.entry("bn-1".into()).or_default().push("bn-99".into());
        let g = layout(&ids(2), &b, &[]);
        assert_eq!(g.edges.len(), 1);
    }

    #[test]
    fn nodes_in_a_column_never_overlap() {
        // One blocker fanning out to eight bones.
        let pairs: Vec<_> = (1..9).map(|i| (0, i)).collect();
        let g = layout(&ids(9), &blockers(&pairs), &[]);
        let mut ys: Vec<f32> = (1..9).map(|i| node(&g, i).y).collect();
        ys.sort_by(f32::total_cmp);
        for w in ys.windows(2) {
            assert!(w[1] - w[0] >= NODE_H + ROW_GAP - 0.01, "{ys:?}");
        }
        // The blocker is centered on its fan.
        let mid = (ys[0] + ys[7]) / 2.;
        assert!(
            (node(&g, 0).y - mid).abs() < 1.,
            "{} vs {mid}",
            node(&g, 0).y
        );
    }

    #[test]
    fn crossings_are_removed_when_possible() {
        // 0→3, 1→2: list order would cross; the layout should not.
        let g = layout(&ids(4), &blockers(&[(0, 3), (1, 2)]), &[]);
        let (y0, y1, y2, y3) = (node(&g, 0).y, node(&g, 1).y, node(&g, 2).y, node(&g, 3).y);
        assert_eq!(y0 < y1, y3 < y2, "{y0} {y1} {y2} {y3}");
    }

    #[test]
    fn cycles_do_not_hang_or_panic() {
        let g = layout(&ids(3), &blockers(&[(0, 1), (1, 2), (2, 0)]), &[]);
        assert_eq!(g.nodes.len(), 3);
        assert_eq!(g.edges.len(), 3);
        for e in &g.edges {
            assert!(e.points.len() >= 2);
        }
    }

    #[test]
    fn related_links_join_groups_without_layering() {
        let rel = vec![("bn-1".to_string(), "bn-2".to_string())];
        let g = layout(&ids(3), &blockers(&[(0, 1)]), &rel);
        assert_eq!(g.nodes.len(), 3);
        assert_eq!(g.unlinked, 0);
        assert!(node(&g, 2).x > node(&g, 1).x, "beside its partner");
        assert!(g.edges.iter().any(|e| e.kind == EdgeKind::Related));
    }

    #[test]
    fn separate_groups_do_not_overlap() {
        let g = layout(&ids(6), &blockers(&[(0, 1), (2, 3), (4, 5)]), &[]);
        for a in &g.nodes {
            for b in &g.nodes {
                if a.id == b.id {
                    continue;
                }
                let apart = (a.x - b.x).abs() >= NODE_W || (a.y - b.y).abs() >= NODE_H;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn place_respects_gaps_and_order() {
        let y = place(&[10., 0., 5.], &[4., 4.]);
        assert!(
            y[1] - y[0] >= 4. - 1e-4 && y[2] - y[1] >= 4. - 1e-4,
            "{y:?}"
        );
        let y = place(&[0., 100.], &[4.]);
        assert_eq!(y, vec![0., 100.]);
    }
}
