//! Two-tier search, as in the TUI's slash search.
//!
//! Tier 1 (`fast`) runs lexical + structural ranking and returns at once.
//! Tier 2 (`semantic`) adds embedding similarity; it is slower, so the GUI
//! runs it in the background and swaps the results in when they arrive.

use bones_core::db::query;
use bones_search::fusion::{hybrid_search, hybrid_search_fast};
use bones_search::semantic::SemanticModel;
use std::path::Path;
use std::sync::Arc;

const LIMIT: usize = 200;
const RRF_K: usize = 60;

/// Single words become prefix queries, as the TUI does.
pub fn effective_query(query: &str) -> String {
    let q = query.trim();
    if !q.contains(' ') && !q.contains('*') && !q.contains(':') {
        format!("{q}*")
    } else {
        q.to_string()
    }
}

/// Tier-1 search. `None` means search is unavailable (fall back to substring).
pub fn fast(db_path: &Path, query: &str) -> Option<Vec<String>> {
    let conn = query::try_open_projection(db_path).ok().flatten()?;
    match hybrid_search_fast(&effective_query(query), &conn, LIMIT, RRF_K) {
        Ok(hits) => Some(hits.into_iter().map(|h| h.item_id).collect()),
        Err(err) => {
            tracing::warn!("fast search failed: {err:#}");
            None
        }
    }
}

/// Tier-2 search with the semantic model.
pub fn semantic(db_path: &Path, model: &SemanticModel, query: &str) -> Option<Vec<String>> {
    let conn = query::try_open_projection(db_path).ok().flatten()?;
    match hybrid_search(&effective_query(query), &conn, Some(model), LIMIT, RRF_K) {
        Ok(hits) => Some(hits.into_iter().map(|h| h.item_id).collect()),
        Err(err) => {
            tracing::debug!("semantic refinement failed: {err:#}");
            None
        }
    }
}

/// Load the semantic model when the project enables it. Slow: call it off
/// the UI thread.
pub fn load_model(project_root: &Path) -> Option<Arc<SemanticModel>> {
    let enabled = bones_core::config::load_project_config(project_root)
        .map(|cfg| cfg.search.semantic)
        .unwrap_or(true);
    if !enabled {
        return None;
    }
    match SemanticModel::load() {
        Ok(model) => Some(Arc::new(model)),
        Err(err) => {
            tracing::warn!("semantic model unavailable; lexical search only: {err}");
            None
        }
    }
}
