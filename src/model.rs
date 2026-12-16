//! Data model for the bones GUI.
//!
//! The filter, sort and ordering logic below is ported unchanged from the
//! `bn` TUI (`bones-cli/src/tui/list/state.rs`) so the two views order bones
//! the same way.

#![allow(dead_code)]

use anyhow::{Context, Result};
use bones_core::db::query::{self, ItemFilter, QueryItem, SortOrder};
use std::collections::{HashMap, HashSet};
use std::path::Path;

// Data types
// ---------------------------------------------------------------------------

/// Filter criteria applied to the item list.
#[derive(Debug, Clone, Default)]
pub struct FilterState {
    /// Filter by lifecycle state (open, doing, done, archived).
    pub state: Option<String>,
    /// Filter by item kind (task, goal, bug).
    pub kind: Option<String>,
    /// Filter by label (substring match on the label string).
    pub label: Option<String>,
    /// Filter by urgency (urgent, default, punt).
    pub urgency: Option<String>,
    /// Free-text search query (matches against title via substring).
    pub search_query: String,
}

impl FilterState {
    /// Returns true if no filter criteria are active.
    pub const fn is_empty(&self) -> bool {
        self.state.is_none()
            && self.kind.is_none()
            && self.label.is_none()
            && self.urgency.is_none()
            && self.search_query.is_empty()
    }

    /// Apply this filter to a list of items.
    ///
    /// Returns a new vec containing only items that match all active criteria.
    pub fn apply(&self, items: &[WorkItem]) -> Vec<WorkItem> {
        items
            .iter()
            .filter(|item| self.matches(item))
            .cloned()
            .collect()
    }

    /// Returns true if the item satisfies all active filter criteria.
    pub fn matches(&self, item: &WorkItem) -> bool {
        if let Some(ref state) = self.state
            && item.state != *state
        {
            return false;
        }
        if let Some(ref kind) = self.kind
            && item.kind != *kind
        {
            return false;
        }
        if let Some(ref urgency) = self.urgency
            && item.urgency != *urgency
        {
            return false;
        }
        if let Some(ref label) = self.label
            && !item.labels.iter().any(|l| l.contains(label.as_str()))
        {
            return false;
        }
        if !self.search_query.is_empty() {
            let q = self.search_query.to_ascii_lowercase();
            if !item.title.to_ascii_lowercase().contains(&q)
                && !item.item_id.to_ascii_lowercase().contains(&q)
            {
                return false;
            }
        }
        true
    }
}

/// Sort field for the item list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortField {
    /// Sort by dependency execution order (blockers before blocked),
    /// using priority as the tie-breaker among ready items.
    #[default]
    Execution,
    /// Sort by priority: urgent → default → punt, then `updated_at` desc.
    Priority,
    /// Sort by `created_at` descending (newest first).
    Created,
    /// Sort by `updated_at` descending (most recently changed first).
    Updated,
    /// Sort by label/tag alphabetically, then by `updated_at` within each group.
    Tags,
}

impl SortField {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Execution => "execution",
            Self::Priority => "priority",
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Tags => "tags",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Execution => Self::Priority,
            Self::Priority => Self::Created,
            Self::Created => Self::Updated,
            Self::Updated => Self::Tags,
            Self::Tags => Self::Execution,
        }
    }
}

/// A single item held in memory by the list view.
#[derive(Debug, Clone)]
pub struct WorkItem {
    pub item_id: String,
    pub title: String,
    pub kind: String,
    pub state: String,
    pub urgency: String,
    pub size: Option<String>,
    pub labels: Vec<String>,
    pub created_at_us: i64,
    pub updated_at_us: i64,
}

impl WorkItem {
    /// Construct from a `QueryItem` plus its label list.
    pub fn from_query(qi: QueryItem, labels: Vec<String>) -> Self {
        Self {
            item_id: qi.item_id,
            title: qi.title,
            kind: qi.kind,
            state: qi.state,
            urgency: qi.urgency,
            size: qi.size,
            labels,
            created_at_us: qi.created_at_us,
            updated_at_us: qi.updated_at_us,
        }
    }
}

pub fn local_search_rank(item: &WorkItem, query: &str) -> Option<usize> {
    let item_id = item.item_id.to_ascii_lowercase();
    if item_id == query {
        return Some(0);
    }
    if item_id.starts_with(query) {
        return Some(1);
    }
    if item_id.contains(query) {
        return Some(2);
    }
    if item.title.to_ascii_lowercase().contains(query) {
        return Some(3);
    }
    None
}

pub fn search_sort_key(
    item: &WorkItem,
    query: &str,
    rank_index: &HashMap<&str, usize>,
) -> (usize, usize) {
    match local_search_rank(item, query) {
        Some(rank @ 0..=2) => (rank, 0),
        _ => rank_index
            .get(item.item_id.as_str())
            .map_or((4, 0), |rank| (3, *rank)),
    }
}

#[derive(Debug, Clone)]
pub struct DetailComment {
    pub author: String,
    pub body: String,
    pub created_at_us: i64,
}

#[derive(Debug, Clone)]
pub struct DetailRef {
    pub id: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DetailItem {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub kind: String,
    pub state: String,
    pub urgency: String,
    pub size: Option<String>,
    pub parent_id: Option<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub blockers: Vec<DetailRef>,
    pub blocked: Vec<DetailRef>,
    pub relationships: Vec<DetailRef>,
    pub comments: Vec<DetailComment>,
    pub created_at_us: i64,
    pub updated_at_us: i64,
}

pub fn urgency_rank(u: &str) -> u8 {
    match u {
        "urgent" => 0,
        "default" => 1,
        "punt" => 2,
        _ => 3,
    }
}

pub fn is_related_link(link_type: &str) -> bool {
    matches!(link_type, "related_to" | "related" | "relates")
}

pub fn load_detail_refs(
    conn: &rusqlite::Connection,
    mut ids: Vec<String>,
) -> Result<Vec<DetailRef>> {
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .map(|id| {
            let title = query::get_item(conn, &id, false)?.map(|item| item.title);
            Ok(DetailRef { id, title })
        })
        .collect()
}

/// Sort a mutable slice of `WorkItem` by the given `SortField`.
///
/// Uses `sort_unstable_by` because every comparator below breaks ties on
/// `item_id`, which makes the ordering total and deterministic — `item_id`
/// is unique per row, so stability adds no visible guarantee.
pub fn sort_items(items: &mut [WorkItem], sort: SortField) {
    items.sort_unstable_by(|a, b| match sort {
        SortField::Execution => urgency_rank(&a.urgency)
            .cmp(&urgency_rank(&b.urgency))
            .then_with(|| b.updated_at_us.cmp(&a.updated_at_us))
            .then_with(|| a.item_id.cmp(&b.item_id)),
        SortField::Priority => urgency_rank(&a.urgency)
            .cmp(&urgency_rank(&b.urgency))
            .then_with(|| b.updated_at_us.cmp(&a.updated_at_us))
            .then_with(|| a.item_id.cmp(&b.item_id)),
        SortField::Created => b
            .created_at_us
            .cmp(&a.created_at_us)
            .then_with(|| a.item_id.cmp(&b.item_id)),
        SortField::Updated => b
            .updated_at_us
            .cmp(&a.updated_at_us)
            .then_with(|| a.item_id.cmp(&b.item_id)),
        SortField::Tags => {
            let a_tag = a.labels.first().map(String::as_str).unwrap_or("\u{ffff}");
            let b_tag = b.labels.first().map(String::as_str).unwrap_or("\u{ffff}");
            a_tag
                .cmp(b_tag)
                .then_with(|| b.updated_at_us.cmp(&a.updated_at_us))
                .then_with(|| a.item_id.cmp(&b.item_id))
        }
    });
}

pub fn sort_items_execution(items: &mut Vec<WorkItem>, blocker_map: &HashMap<String, Vec<String>>) {
    if items.is_empty() {
        return;
    }

    let base_order: Vec<String> = items.iter().map(|item| item.item_id.clone()).collect();
    let base_rank: HashMap<String, usize> = base_order
        .iter()
        .enumerate()
        .map(|(idx, id)| (id.clone(), idx))
        .collect();
    let id_set: HashSet<String> = base_order.iter().cloned().collect();

    let mut indegree: HashMap<String, usize> =
        base_order.iter().map(|id| (id.clone(), 0)).collect();
    let mut outgoing: HashMap<String, Vec<String>> = HashMap::new();

    for blocked_id in &base_order {
        if let Some(blockers) = blocker_map.get(blocked_id) {
            for blocker_id in blockers {
                if !id_set.contains(blocker_id) {
                    continue;
                }
                *indegree.entry(blocked_id.clone()).or_insert(0) += 1;
                outgoing
                    .entry(blocker_id.clone())
                    .or_default()
                    .push(blocked_id.clone());
            }
        }
    }

    let mut ready: Vec<String> = base_order
        .iter()
        .filter(|id| indegree.get(*id).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();

    let mut ordered_ids = Vec::with_capacity(base_order.len());
    while let Some(next_id) = ready.first().cloned() {
        ready.remove(0);
        ordered_ids.push(next_id.clone());

        if let Some(children) = outgoing.get(&next_id) {
            for child in children {
                if let Some(deg) = indegree.get_mut(child) {
                    if *deg > 0 {
                        *deg -= 1;
                    }
                    if *deg == 0 {
                        let rank = base_rank.get(child).copied().unwrap_or(usize::MAX);
                        let insert_at = ready
                            .binary_search_by_key(&rank, |id| {
                                base_rank.get(id).copied().unwrap_or(usize::MAX)
                            })
                            .unwrap_or_else(|idx| idx);
                        ready.insert(insert_at, child.clone());
                    }
                }
            }
        }
    }

    if ordered_ids.len() < base_order.len() {
        for id in &base_order {
            if !ordered_ids.iter().any(|seen| seen == id) {
                ordered_ids.push(id.clone());
            }
        }
    }

    let mut by_id: HashMap<String, WorkItem> = items
        .drain(..)
        .map(|item| (item.item_id.clone(), item))
        .collect();
    for item_id in ordered_ids {
        if let Some(item) = by_id.remove(&item_id) {
            items.push(item);
        }
    }
}

pub fn load_blocker_map(conn: &rusqlite::Connection) -> Result<HashMap<String, Vec<String>>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, depends_on_item_id
         FROM item_dependencies
         WHERE link_type IN ('blocks', 'blocked_by')
         ORDER BY item_id, depends_on_item_id",
    )?;

    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;

    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (item_id, blocker_id) = row?;
        map.entry(item_id).or_default().push(blocker_id);
    }

    for blockers in map.values_mut() {
        blockers.sort_unstable();
        blockers.dedup();
    }

    Ok(map)
}

/// `related_to` links as unordered pairs, smaller id first, sorted.
pub fn load_related(conn: &rusqlite::Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, depends_on_item_id FROM item_dependencies
         WHERE link_type IN ('related_to', 'related', 'relates')",
    )?;
    let mut out = stmt
        .query_map([], |row| {
            let (a, b): (String, String) = (row.get(0)?, row.get(1)?);
            Ok(if a <= b { (a, b) } else { (b, a) })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

pub fn build_hierarchy_order(
    sorted_items: Vec<WorkItem>,
    parent_map: &HashMap<String, Option<String>>,
) -> (Vec<WorkItem>, Vec<usize>) {
    if sorted_items.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let sorted_ids: Vec<String> = sorted_items.iter().map(|i| i.item_id.clone()).collect();
    let id_set: HashSet<String> = sorted_ids.iter().cloned().collect();

    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots: Vec<String> = Vec::new();

    for item_id in &sorted_ids {
        let parent_id = parent_map.get(item_id).cloned().flatten();
        if let Some(parent_id) = parent_id {
            if id_set.contains(&parent_id) {
                children.entry(parent_id).or_default().push(item_id.clone());
            } else {
                roots.push(item_id.clone());
            }
        } else {
            roots.push(item_id.clone());
        }
    }

    let mut by_id: HashMap<String, WorkItem> = sorted_items
        .into_iter()
        .map(|item| (item.item_id.clone(), item))
        .collect();
    let mut visited: HashSet<String> = HashSet::new();
    let mut ordered = Vec::new();
    let mut depths = Vec::new();

    fn visit(
        item_id: &str,
        depth: usize,
        children: &HashMap<String, Vec<String>>,
        by_id: &mut HashMap<String, WorkItem>,
        visited: &mut HashSet<String>,
        ordered: &mut Vec<WorkItem>,
        depths: &mut Vec<usize>,
    ) {
        if !visited.insert(item_id.to_string()) {
            return;
        }

        if let Some(item) = by_id.remove(item_id) {
            ordered.push(item);
            depths.push(depth);
        }

        if let Some(kids) = children.get(item_id) {
            for child in kids {
                visit(child, depth + 1, children, by_id, visited, ordered, depths);
            }
        }
    }

    for root in &roots {
        visit(
            root,
            0,
            &children,
            &mut by_id,
            &mut visited,
            &mut ordered,
            &mut depths,
        );
    }

    for item_id in &sorted_ids {
        if !visited.contains(item_id) {
            visit(
                item_id,
                0,
                &children,
                &mut by_id,
                &mut visited,
                &mut ordered,
                &mut depths,
            );
        }
    }

    (ordered, depths)
}

pub fn build_dependency_order(
    sorted_items: Vec<WorkItem>,
    blocker_map: &HashMap<String, Vec<String>>,
    parent_map: &HashMap<String, Option<String>>,
) -> (Vec<WorkItem>, Vec<usize>) {
    if sorted_items.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let sorted_ids: Vec<String> = sorted_items
        .iter()
        .map(|item| item.item_id.clone())
        .collect();
    let id_set: HashSet<String> = sorted_ids.iter().cloned().collect();
    let base_rank: HashMap<String, usize> = sorted_ids
        .iter()
        .enumerate()
        .map(|(idx, id)| (id.clone(), idx))
        .collect();

    // Build parent-child tree from the parent_map (hierarchy relationships).
    // An item whose parent_id points to an item in the current set is a
    // hierarchy child.
    let mut hierarchy_children: HashMap<String, Vec<String>> = HashMap::new();
    let mut has_hierarchy_parent: HashSet<String> = HashSet::new();
    for item_id in &sorted_ids {
        if let Some(Some(pid)) = parent_map.get(item_id)
            && id_set.contains(pid)
        {
            hierarchy_children
                .entry(pid.clone())
                .or_default()
                .push(item_id.clone());
            has_hierarchy_parent.insert(item_id.clone());
        }
    }
    // Sort hierarchy children by their execution rank so they appear in
    // the right relative order under their parent.
    for kids in hierarchy_children.values_mut() {
        kids.sort_by_key(|id| base_rank.get(id).copied().unwrap_or(usize::MAX));
    }

    // Build a lookup: item_id -> parent_id (for items that have a hierarchy parent).
    let mut item_parent: HashMap<String, String> = HashMap::new();
    for item_id in &sorted_ids {
        if let Some(Some(pid)) = parent_map.get(item_id)
            && id_set.contains(pid)
        {
            item_parent.insert(item_id.clone(), pid.clone());
        }
    }

    // Build dependency nesting.  Items with a hierarchy parent can still nest
    // under a blocker *if that blocker shares the same hierarchy parent* (i.e.
    // both are siblings under the same goal).  This preserves intra-phase
    // dependency indentation while keeping cross-phase items grouped under
    // their parent goal.
    let mut primary_blocker: HashMap<String, String> = HashMap::new();
    for blocked_id in &sorted_ids {
        let Some(blockers) = blocker_map.get(blocked_id) else {
            continue;
        };

        let blocked_parent = item_parent.get(blocked_id);

        let chosen = blockers
            .iter()
            .filter(|blocker_id| {
                if !id_set.contains((*blocker_id).as_str()) {
                    return false;
                }
                // If blocked item has a hierarchy parent, only nest under a
                // blocker that shares the same parent (sibling dependency).
                if let Some(bp) = blocked_parent {
                    let blocker_parent = item_parent.get((*blocker_id).as_str());
                    return blocker_parent == Some(bp);
                }
                true
            })
            .min_by_key(|blocker_id| {
                base_rank
                    .get((*blocker_id).as_str())
                    .copied()
                    .unwrap_or(usize::MAX)
            })
            .cloned();

        if let Some(blocker_id) = chosen {
            primary_blocker.insert(blocked_id.clone(), blocker_id);
        }
    }

    // Merge dependency children and hierarchy children into one tree.
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    for (blocked_id, blocker_id) in &primary_blocker {
        children
            .entry(blocker_id.clone())
            .or_default()
            .push(blocked_id.clone());
    }
    for dep_children in children.values_mut() {
        dep_children.sort_by_key(|item_id| {
            base_rank
                .get(item_id.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    // Layer hierarchy children on top.  Only add children that are NOT already
    // nested under a sibling blocker (those are reachable via the dependency
    // tree within the parent group).
    for (parent_id, kids) in &hierarchy_children {
        let entry = children.entry(parent_id.clone()).or_default();
        let mut top_kids: Vec<String> = kids
            .iter()
            .filter(|kid| !primary_blocker.contains_key((*kid).as_str()))
            .cloned()
            .collect();
        top_kids.append(entry);
        *entry = top_kids;
    }

    // A root is any item that is neither a dependency child nor a hierarchy
    // child.
    let roots: Vec<String> = sorted_ids
        .iter()
        .filter(|item_id| {
            !primary_blocker.contains_key((*item_id).as_str())
                && !has_hierarchy_parent.contains((*item_id).as_str())
        })
        .cloned()
        .collect();

    let mut by_id: HashMap<String, WorkItem> = sorted_items
        .into_iter()
        .map(|item| (item.item_id.clone(), item))
        .collect();
    let mut visited: HashSet<String> = HashSet::new();
    let mut ordered = Vec::new();
    let mut depths = Vec::new();

    fn visit(
        item_id: &str,
        depth: usize,
        children: &HashMap<String, Vec<String>>,
        by_id: &mut HashMap<String, WorkItem>,
        visited: &mut HashSet<String>,
        ordered: &mut Vec<WorkItem>,
        depths: &mut Vec<usize>,
    ) {
        if !visited.insert(item_id.to_string()) {
            return;
        }

        if let Some(item) = by_id.remove(item_id) {
            ordered.push(item);
            depths.push(depth);
        }

        if let Some(direct) = children.get(item_id) {
            for child_id in direct {
                visit(
                    child_id,
                    depth + 1,
                    children,
                    by_id,
                    visited,
                    ordered,
                    depths,
                );
            }
        }
    }

    for root_id in &roots {
        visit(
            root_id,
            0,
            &children,
            &mut by_id,
            &mut visited,
            &mut ordered,
            &mut depths,
        );
    }

    for item_id in &sorted_ids {
        if !visited.contains(item_id) {
            visit(
                item_id,
                0,
                &children,
                &mut by_id,
                &mut visited,
                &mut ordered,
                &mut depths,
            );
        }
    }

    (ordered, depths)
}

// ---------------------------------------------------------------------------
// GUI additions: snapshot loading and visible-row computation
// ---------------------------------------------------------------------------

/// Everything the list needs, read from the projection in one pass.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub items: Vec<WorkItem>,
    pub parent_map: HashMap<String, Option<String>>,
    pub blocker_map: HashMap<String, Vec<String>>,
    /// `related_to` links as unordered pairs (smaller id first), sorted.
    pub related: Vec<(String, String)>,
    /// Active bones with at least one blocker that is not closed.
    pub blocked: HashSet<String>,
    /// For each parent: (closed children, all children).
    pub progress: HashMap<String, (usize, usize)>,
}

impl Snapshot {
    /// Load all non-deleted bones. Returns an empty snapshot when the
    /// projection database does not exist yet.
    pub fn load(db_path: &Path) -> Result<Self> {
        let Some(conn) = query::try_open_projection(db_path)? else {
            return Ok(Self::default());
        };
        let filter = ItemFilter {
            include_deleted: false,
            sort: SortOrder::UpdatedDesc,
            ..Default::default()
        };
        let raw = query::list_items(&conn, &filter).context("list_items")?;
        let blocker_map = load_blocker_map(&conn).unwrap_or_default();
        let related = load_related(&conn).unwrap_or_default();
        let mut parent_map = HashMap::new();
        let items = raw
            .into_iter()
            .map(|qi| {
                parent_map.insert(qi.item_id.clone(), qi.parent_id.clone());
                let labels = query::get_labels(&conn, &qi.item_id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|l| l.label)
                    .collect();
                WorkItem::from_query(qi, labels)
            })
            .collect();
        let mut snap = Self {
            items,
            parent_map,
            blocker_map,
            related,
            blocked: HashSet::new(),
            progress: HashMap::new(),
        };
        snap.blocked = snap.compute_blocked();
        snap.progress = snap.compute_progress();
        Ok(snap)
    }

    fn compute_progress(&self) -> HashMap<String, (usize, usize)> {
        let state: HashMap<&str, &str> = self
            .items
            .iter()
            .map(|i| (i.item_id.as_str(), i.state.as_str()))
            .collect();
        let mut out: HashMap<String, (usize, usize)> = HashMap::new();
        for (child, parent) in &self.parent_map {
            let (Some(parent), Some(st)) = (parent, state.get(child.as_str())) else {
                continue;
            };
            let e = out.entry(parent.clone()).or_default();
            e.1 += 1;
            if is_closed(st) {
                e.0 += 1;
            }
        }
        out
    }

    fn compute_blocked(&self) -> HashSet<String> {
        let state: HashMap<&str, &str> = self
            .items
            .iter()
            .map(|i| (i.item_id.as_str(), i.state.as_str()))
            .collect();
        self.items
            .iter()
            .filter(|i| !is_closed(&i.state))
            .filter(|i| {
                self.blocker_map.get(&i.item_id).is_some_and(|bs| {
                    bs.iter()
                        .any(|b| state.get(b.as_str()).is_some_and(|s| !is_closed(s)))
                })
            })
            .map(|i| i.item_id.clone())
            .collect()
    }

    /// Bones a sidebar view would show, ignoring other filters.
    pub fn count(&self, view: View) -> usize {
        self.items.iter().filter(|i| view.includes(i, self)).count()
    }

    /// Children of `id`, in snapshot order.
    pub fn children_of(&self, id: &str) -> Vec<&WorkItem> {
        self.items
            .iter()
            .filter(|i| self.parent_map.get(&i.item_id).and_then(|p| p.as_deref()) == Some(id))
            .collect()
    }

    pub fn done_count(&self) -> usize {
        self.items.iter().filter(|i| is_closed(&i.state)).count()
    }

    pub fn find(&self, id: &str) -> Option<&WorkItem> {
        self.items.iter().find(|i| i.item_id == id)
    }

    /// Distinct labels across all bones, sorted.
    pub fn all_labels(&self) -> Vec<String> {
        let mut set: Vec<String> = self
            .items
            .iter()
            .flat_map(|i| i.labels.iter().cloned())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        set.sort_unstable();
        set
    }
}

pub fn is_closed(state: &str) -> bool {
    state == "done" || state == "archived"
}

/// One row of the visible list.
#[derive(Debug, Clone)]
pub enum Row {
    Bone {
        item: WorkItem,
        depth: usize,
    },
    /// The "Done" divider before closed bones.
    DoneDivider,
}

/// The sidebar's saved views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum View {
    /// Open and doing: the TUI's default list.
    #[default]
    Active,
    /// Active and not blocked by anything still open.
    Ready,
    /// Active but waiting on an open blocker.
    Blocked,
    Doing,
    Open,
    /// Done and archived.
    Done,
    /// Everything, closed bones below a divider (the TUI with `D`).
    All,
}

impl View {
    pub const ALL: [Self; 7] = [
        Self::Active,
        Self::Ready,
        Self::Blocked,
        Self::Doing,
        Self::Open,
        Self::Done,
        Self::All,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Ready => "Ready",
            Self::Blocked => "Blocked",
            Self::Doing => "In progress",
            Self::Open => "Backlog",
            Self::Done => "Done",
            Self::All => "All bones",
        }
    }

    pub fn includes(self, item: &WorkItem, snap: &Snapshot) -> bool {
        let closed = is_closed(&item.state);
        match self {
            Self::Active => !closed,
            Self::Ready => !closed && !snap.blocked.contains(&item.item_id),
            Self::Blocked => snap.blocked.contains(&item.item_id),
            Self::Doing => item.state == "doing",
            Self::Open => item.state == "open",
            Self::Done => closed,
            Self::All => true,
        }
    }
}

/// Inputs to [`compute_rows`] besides the snapshot.
#[derive(Debug, Clone, Default)]
pub struct ViewOptions {
    pub filter: FilterState,
    pub sort: SortField,
    pub view: View,
    /// Ranked ids from hybrid search, when a query is active and search ran.
    pub search_ids: Option<Vec<String>>,
}

/// Filter, sort and nest bones the same way the TUI's
/// `apply_filter_and_sort` does.
pub fn compute_rows(snap: &Snapshot, opts: &ViewOptions) -> Vec<Row> {
    let mut base_filter = opts.filter.clone();
    base_filter.search_query.clear();
    let mut filtered = base_filter.apply(&snap.items);
    filtered.retain(|i| opts.view.includes(i, snap));

    let query_active = !opts.filter.search_query.trim().is_empty();
    let ranked = query_active && opts.search_ids.is_some();
    if query_active {
        let q = opts.filter.search_query.trim().to_ascii_lowercase();
        if let Some(ids) = &opts.search_ids {
            let rank_index: HashMap<&str, usize> = ids
                .iter()
                .enumerate()
                .map(|(idx, id)| (id.as_str(), idx))
                .collect();
            filtered.retain(|b| {
                rank_index.contains_key(b.item_id.as_str()) || local_search_rank(b, &q).is_some()
            });
            filtered.sort_unstable_by(|a, b| {
                search_sort_key(a, &q, &rank_index)
                    .cmp(&search_sort_key(b, &q, &rank_index))
                    .then_with(|| a.item_id.cmp(&b.item_id))
            });
        } else {
            filtered.retain(|b| local_search_rank(b, &q).is_some());
        }
    }

    let (mut done, mut active): (Vec<_>, Vec<_>) =
        filtered.into_iter().partition(|i| is_closed(&i.state));

    if !query_active {
        match opts.sort {
            SortField::Execution => {
                sort_items(&mut active, SortField::Priority);
                sort_items_execution(&mut active, &snap.blocker_map);
            }
            other => sort_items(&mut active, other),
        }
    }

    let (ordered, depths) = if ranked {
        let len = active.len();
        (active, vec![0; len])
    } else if !query_active && opts.sort == SortField::Execution {
        build_dependency_order(active, &snap.blocker_map, &snap.parent_map)
    } else {
        build_hierarchy_order(active, &snap.parent_map)
    };

    let mut rows: Vec<Row> = ordered
        .into_iter()
        .zip(depths)
        .map(|(item, depth)| Row::Bone { item, depth })
        .collect();

    if !done.is_empty() {
        done.sort_unstable_by(|a, b| {
            b.updated_at_us
                .cmp(&a.updated_at_us)
                .then_with(|| a.item_id.cmp(&b.item_id))
        });
        // The divider only separates; a done-only view needs none.
        if !rows.is_empty() {
            rows.push(Row::DoneDivider);
        }
        rows.extend(done.into_iter().map(|item| Row::Bone { item, depth: 0 }));
    }
    rows
}

/// Load the full detail record for one bone.
pub fn load_detail(db_path: &Path, item_id: &str) -> Result<DetailItem> {
    let conn = query::try_open_projection(db_path)?
        .ok_or_else(|| anyhow::anyhow!("projection database not found"))?;
    let item = query::get_item(&conn, item_id, false)?
        .ok_or_else(|| anyhow::anyhow!("bone '{item_id}' not found"))?;
    let labels = query::get_labels(&conn, item_id)?
        .into_iter()
        .map(|l| l.label)
        .collect();
    let assignees = query::get_assignees(&conn, item_id)?
        .into_iter()
        .map(|a| a.agent)
        .collect();

    let mut blocker_ids = Vec::new();
    let mut blocked_ids = Vec::new();
    let mut related_ids = Vec::new();
    for dep in query::get_dependencies(&conn, item_id)? {
        if is_related_link(&dep.link_type) {
            related_ids.push(dep.depends_on_item_id);
        } else {
            blocker_ids.push(dep.depends_on_item_id);
        }
    }
    for dep in query::get_dependents(&conn, item_id)? {
        if is_related_link(&dep.link_type) {
            related_ids.push(dep.item_id);
        } else {
            blocked_ids.push(dep.item_id);
        }
    }

    let mut comments: Vec<DetailComment> = query::get_comments(&conn, item_id, Some(200), None)?
        .into_iter()
        .map(|c| DetailComment {
            author: c.author,
            body: c.body,
            created_at_us: c.created_at_us,
        })
        .collect();
    comments.sort_by_key(|c| c.created_at_us);

    Ok(DetailItem {
        id: item.item_id,
        title: item.title,
        description: item.description,
        kind: item.kind,
        state: item.state,
        urgency: item.urgency,
        size: item.size,
        parent_id: item.parent_id,
        labels,
        assignees,
        blockers: load_detail_refs(&conn, blocker_ids)?,
        blocked: load_detail_refs(&conn, blocked_ids)?,
        relationships: load_detail_refs(&conn, related_ids)?,
        comments,
        created_at_us: item.created_at_us,
        updated_at_us: item.updated_at_us,
    })
}

// ---------------------------------------------------------------------------
// Link editing (ported from the TUI's edit-link modal)
// ---------------------------------------------------------------------------

/// Which end of a link the current bone is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkDirection {
    /// The link event is recorded on the current bone.
    Outgoing,
    /// The link event is recorded on the peer.
    Incoming,
}

/// A relationship as shown to the user, from the current bone's view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelType {
    Blocks,
    BlockedBy,
    Related,
    ChildOf,
    ParentOf,
}

impl RelType {
    pub const ALL: [Self; 5] = [
        Self::Blocks,
        Self::BlockedBy,
        Self::Related,
        Self::ChildOf,
        Self::ParentOf,
    ];
    /// The types the "add link" picker offers (the TUI offers no Related there).
    pub const ADDABLE: [Self; 5] = Self::ALL;

    pub const fn label(self) -> &'static str {
        match self {
            Self::Blocks => "Blocks",
            Self::BlockedBy => "Blocked by",
            Self::Related => "Related",
            Self::ChildOf => "Child of",
            Self::ParentOf => "Parent of",
        }
    }

    pub const fn is_hierarchy(self) -> bool {
        matches!(self, Self::ChildOf | Self::ParentOf)
    }

    /// Types a link of this family may be changed into. Hierarchy links only
    /// flip direction; dependency links switch among themselves.
    pub fn family(self) -> &'static [Self] {
        if self.is_hierarchy() {
            &[Self::ChildOf, Self::ParentOf]
        } else {
            &[Self::Blocks, Self::BlockedBy, Self::Related]
        }
    }
}

/// One existing link, plus the change the user proposes.
#[derive(Debug, Clone)]
pub struct EditableLink {
    pub peer_id: String,
    pub peer_title: Option<String>,
    /// Link type as stored (`blocks`, `related_to`, or `parent`).
    pub original_type: String,
    pub original_direction: LinkDirection,
    pub original_rel: RelType,
    pub current: RelType,
    pub deleted: bool,
}

impl EditableLink {
    pub fn is_changed(&self) -> bool {
        self.deleted || self.current != self.original_rel
    }
}

/// Gather every link touching `item_id`.
pub fn load_links(db_path: &Path, detail: &DetailItem) -> Result<Vec<EditableLink>> {
    let conn = query::try_open_projection(db_path)?
        .ok_or_else(|| anyhow::anyhow!("projection database not found"))?;
    let title_of = |id: &str| {
        query::get_item(&conn, id, false)
            .ok()
            .flatten()
            .map(|i| i.title)
    };
    let item_id = detail.id.as_str();
    let mut links = Vec::new();
    let mut push = |peer_id: String, ty: String, dir, rel| {
        let peer_title = title_of(&peer_id);
        links.push(EditableLink {
            peer_id,
            peer_title,
            original_type: ty,
            original_direction: dir,
            original_rel: rel,
            current: rel,
            deleted: false,
        });
    };

    for dep in query::get_dependencies(&conn, item_id)? {
        let rel = if is_related_link(&dep.link_type) {
            RelType::Related
        } else {
            RelType::BlockedBy
        };
        push(
            dep.depends_on_item_id,
            dep.link_type,
            LinkDirection::Outgoing,
            rel,
        );
    }
    for dep in query::get_dependents(&conn, item_id)? {
        let rel = if is_related_link(&dep.link_type) {
            RelType::Related
        } else {
            RelType::Blocks
        };
        push(dep.item_id, dep.link_type, LinkDirection::Incoming, rel);
    }
    if let Some(parent) = &detail.parent_id {
        push(
            parent.clone(),
            "parent".into(),
            LinkDirection::Outgoing,
            RelType::ChildOf,
        );
    }
    for child in query::get_children(&conn, item_id)? {
        push(
            child.item_id,
            "parent".into(),
            LinkDirection::Incoming,
            RelType::ParentOf,
        );
    }
    Ok(links)
}

// ---------------------------------------------------------------------------
// Display helpers shared with the TUI's look
// ---------------------------------------------------------------------------

pub fn kind_state_icon(kind: &str, state: &str) -> &'static str {
    let done = state == "done";
    match (kind, done) {
        ("task", false) => "▷",
        ("task", true) => "▶",
        ("goal", false) => "◇",
        ("goal", true) => "◆",
        ("bug", false) => "⊘",
        (_, true) => "●",
        _ => "◦",
    }
}

pub fn size_marker(size: &str) -> &str {
    match size {
        "xs" => "⠁",
        "s" => "⠉",
        "m" => "⠛",
        "l" => "⠿",
        "xl" => "⣿",
        other => other,
    }
}

pub fn urgency_label(urgency: &str) -> &str {
    match urgency {
        "default" => "none",
        "punt" => "punted",
        other => other,
    }
}

pub fn format_ts(us: i64) -> String {
    use chrono::{DateTime, Local, Utc};
    DateTime::<Utc>::from_timestamp_micros(us)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| us.to_string())
}

/// "now", "5m", "3h", "2d", "4w" or "2y": at most three characters, so it fits
/// a narrow column.
pub fn relative_ts(us: i64) -> String {
    let now = chrono::Utc::now().timestamp_micros();
    let secs = (now - us).max(0) / 1_000_000;
    match secs {
        0..60 => "now".to_string(),
        60..3_600 => format!("{}m", secs / 60),
        3_600..86_400 => format!("{}h", secs / 3_600),
        86_400..2_419_200 => format!("{}d", secs / 86_400),
        2_419_200..31_536_000 => format!("{}w", secs / 604_800),
        _ => format!("{}y", secs / 31_536_000),
    }
}

/// Find the project root: the nearest ancestor of `start` holding `.bones/`.
pub fn find_project_root(start: &Path) -> Option<std::path::PathBuf> {
    start
        .ancestors()
        .find(|dir| dir.join(".bones").is_dir())
        .map(Path::to_path_buf)
}
