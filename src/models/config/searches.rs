//! Library search terms belong to the browsing profile, never the playback owner.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Config, ProviderKind, SourceId};

const MAX_RECENT_QUERIES: usize = 8;

fn normalize(queries: Vec<String>) -> Vec<String> {
    let mut recent: Vec<String> = Vec::new();
    for query in queries {
        let query = query.trim();
        if !query.is_empty() && !recent.iter().any(|q| q.eq_ignore_ascii_case(query)) {
            recent.push(query.to_owned());
            if recent.len() == MAX_RECENT_QUERIES {
                break;
            }
        }
    }
    recent
}

/// A damaged history should not reset other profiles or unrelated preferences.
pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Vec<String>>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let mut histories = BTreeMap::new();
    if let serde_json::Value::Object(entries) = value {
        for (source, values) in entries {
            if let Ok(queries) = serde_json::from_value::<Vec<String>>(values) {
                histories.insert(source, normalize(queries));
            }
        }
    }
    Ok(histories)
}

impl Config {
    /// Run after legacy profile adoption, before the first source switch. Never
    /// copy a global list to multiple libraries or to Bilibili video search.
    pub(crate) fn migrate_recent_searches(&mut self) {
        if self.recent_searches.is_empty() {
            return;
        }
        let owner = self
            .active_source
            .as_ref()
            .filter(|id| id.provider != ProviderKind::Bilibili)
            .cloned()
            .or_else(|| {
                self.active_profile()
                    .filter(|p| p.is_configured())
                    .map(|p| SourceId::new(ProviderKind::OpenSubsonic, &p.id))
            });
        if let Some(owner) = owner {
            let legacy = std::mem::take(&mut self.recent_searches);
            self.recent_searches_by_source
                .entry(owner.cache_namespace())
                .or_insert_with(|| normalize(legacy));
        }
    }

    pub(crate) fn searches_for(&self, source: &SourceId) -> &[String] {
        self.recent_searches_by_source
            .get(&source.cache_namespace())
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn remember_search(&mut self, source: &SourceId, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() || source.provider == ProviderKind::Bilibili {
            return false;
        }
        let recent = self
            .recent_searches_by_source
            .entry(source.cache_namespace())
            .or_default();
        if recent.first().is_some_and(|q| q == query) {
            return false;
        }
        recent.retain(|q| !q.eq_ignore_ascii_case(query));
        recent.insert(0, query.to_owned());
        recent.truncate(MAX_RECENT_QUERIES);
        true
    }

    pub(crate) fn clear_searches_for(&mut self, source: &SourceId) -> bool {
        self.recent_searches_by_source
            .remove(&source.cache_namespace())
            .is_some()
    }
}
