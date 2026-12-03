use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::Path,
    sync::Mutex,
};

use chaft_core::WorkspaceState;
use chaft_crypto::open_message_markdown;
use chaft_search::{SearchIndex, SearchIndexEntry, query_has_search_terms};
use chaft_types::{ChannelId, EventId, MessageId, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{
    IndexedWorkspaceSearch, LOCAL_SEARCH_RAW_HIT_LIMIT, LOCAL_SECRET_KIND_WORKSPACE_KEY,
    LocalRuntime, RuntimeError, SearchedWorkspace, WorkspaceKey, WorkspaceSearchHit,
    read_local_metadata_file_with_limit, validate_search_query_size,
    validate_workspace_id_reference, verified_local_events_for_runtime, write_derived_cache_file,
};

const SEARCH_WATERMARK_FILE: &str = "search-index-watermarks.json";
const SEARCH_WATERMARK_SCHEMA_VERSION: u32 = 1;
const SEARCH_WATERMARK_MAX_BYTES: usize = 256 * 1024;
const SEARCH_WATERMARK_MAX_WORKSPACES: usize = 256;

static SEARCH_WATERMARK_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchWatermarkEntry {
    workspace_id: String,
    reader_device_id: String,
    event_count: usize,
    ordered_event_inventory_blake3: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchWatermarkCache {
    schema_version: u32,
    workspaces: Vec<SearchWatermarkEntry>,
}

impl Default for SearchWatermarkCache {
    fn default() -> Self {
        Self {
            schema_version: SEARCH_WATERMARK_SCHEMA_VERSION,
            workspaces: Vec::new(),
        }
    }
}

impl LocalRuntime {
    pub(crate) fn open_search_index(&self) -> Result<SearchIndex, RuntimeError> {
        Ok(self.open_search_index_with_rebuild_status()?.0)
    }

    pub(crate) fn open_search_index_with_rebuild_status(
        &self,
    ) -> Result<(SearchIndex, bool), RuntimeError> {
        let (index, rebuilt) = SearchIndex::open_or_rebuild(&self.paths.search_index)?;
        if rebuilt {
            tracing::warn!(
                path = %self.paths.search_index.display(),
                "rebuilt incompatible or corrupt local search index"
            );
        }
        Ok((index, rebuilt))
    }

    pub(crate) fn index_message_plaintext(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        message_id: &MessageId,
        event_id: &EventId,
        physical_ms: i64,
        markdown: &str,
    ) -> Result<(), RuntimeError> {
        let index = self.open_search_index()?;
        let was_indexed = index.is_workspace_indexed(workspace_id)?;
        index.index_message(
            workspace_id,
            channel_id,
            message_id,
            event_id,
            physical_ms,
            markdown,
        )?;
        self.advance_search_watermark_after_local_mutation(workspace_id, was_indexed);
        Ok(())
    }

    pub(crate) fn remove_message_from_search(
        &self,
        workspace_id: &WorkspaceId,
        message_id: &MessageId,
    ) -> Result<(), RuntimeError> {
        let index = self.open_search_index()?;
        let was_indexed = index.is_workspace_indexed(workspace_id)?;
        index.remove_message(workspace_id, message_id)?;
        self.advance_search_watermark_after_local_mutation(workspace_id, was_indexed);
        Ok(())
    }

    pub fn reindex_workspace_search(
        &self,
        workspace_id: WorkspaceId,
    ) -> Result<IndexedWorkspaceSearch, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let workspace_key = self.load_workspace_key(&workspace_id)?;
        if workspace_key.is_none() && !self.has_openmls_group_state(&workspace_id) {
            self.read_local_secret_file(
                &self.workspace_key_path(&workspace_id),
                LOCAL_SECRET_KIND_WORKSPACE_KEY,
            )?;
        }
        self.reindex_workspace_search_with_key(&workspace_id, workspace_key.as_ref())
    }

    pub fn search_workspace_messages(
        &self,
        workspace_id: WorkspaceId,
        query: impl AsRef<str>,
    ) -> Result<SearchedWorkspace, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        let query = query.as_ref().trim().to_owned();
        validate_search_query_size(&query)?;
        if !query_has_search_terms(&query) {
            return Ok(SearchedWorkspace::empty(workspace_id, query));
        }
        let (mut index, rebuilt) = self.open_search_index_with_rebuild_status()?;
        let current_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let current_watermark = self.compute_search_watermark(&workspace_id, &current_event_ids);
        if rebuilt
            || !index.is_workspace_indexed(&workspace_id)?
            || !self.search_watermark_matches(&workspace_id, &current_watermark)
        {
            drop(index);
            self.reindex_workspace_search_if_key_available(&workspace_id)?;
            index = self.open_search_index()?;
        }
        let mut raw_hits = index.search_limited(
            &workspace_id,
            &query,
            LOCAL_SEARCH_RAW_HIT_LIMIT.saturating_add(1),
        )?;
        if raw_hits.is_empty() {
            return Ok(SearchedWorkspace::empty(workspace_id, query));
        }
        let has_more_raw_candidates = raw_hits.len() > LOCAL_SEARCH_RAW_HIT_LIMIT;
        raw_hits.truncate(LOCAL_SEARCH_RAW_HIT_LIMIT);
        let raw_candidate_count = raw_hits.len();
        let raw_hit_event_ids = raw_hits
            .iter()
            .map(|hit| hit.event_id.clone())
            .collect::<Vec<_>>();
        let servable_event_ids = self
            .store
            .filter_servable_event_ids_for_workspace(&workspace_id.0, &raw_hit_event_ids)?
            .into_iter()
            .collect::<BTreeSet<_>>();
        raw_hits.retain(|hit| servable_event_ids.contains(&hit.event_id));
        if raw_hits.is_empty() {
            return Ok(SearchedWorkspace::bounded(
                workspace_id,
                query,
                Vec::new(),
                raw_candidate_count,
                has_more_raw_candidates,
            ));
        }

        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&events)?;
        let applied_event_ids = report.applied_events.into_iter().collect::<BTreeSet<_>>();
        let event_author_and_physical_ms_by_id = events
            .iter()
            .map(|event| {
                (
                    event.event_id.clone(),
                    (
                        event.event.author_device_id.clone(),
                        event.event.timestamp.physical_ms,
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let mut hits: Vec<_> = raw_hits
            .into_iter()
            .filter(|hit| {
                applied_event_ids.contains(&hit.event_id)
                    && state.messages.get(&hit.message_id).is_some_and(|message| {
                        !message.deleted
                            && message.channel_id == hit.channel_id
                            && message.author_event_id == hit.event_id
                    })
                    && state.channel_accessible_to(&hit.channel_id, self.identity.device_id())
            })
            .filter_map(|hit| {
                let (author_device_id, physical_ms) =
                    event_author_and_physical_ms_by_id.get(&hit.event_id)?;
                let channel = state.channels.get(&hit.channel_id)?;
                let author_display_name = state
                    .profiles
                    .get(author_device_id)
                    .map(|profile| profile.display_name.clone());
                let author_avatar_id = state
                    .person_device_links
                    .get(author_device_id)
                    .and_then(|link| state.person_profiles.get(&link.person_id))
                    .map(|profile| profile.avatar_id.trim())
                    .filter(|avatar_id| !avatar_id.is_empty())
                    .map(str::to_owned)
                    .or_else(|| {
                        state
                            .profiles
                            .get(author_device_id)
                            .map(|profile| profile.avatar_id.trim())
                            .filter(|avatar_id| !avatar_id.is_empty())
                            .map(str::to_owned)
                    })
                    .unwrap_or_default();
                Some(WorkspaceSearchHit {
                    workspace_id: workspace_id.0.clone(),
                    event_id: hit.event_id.0,
                    message_id: hit.message_id.0,
                    channel_id: hit.channel_id.0,
                    channel_name: channel.name.clone(),
                    channel_is_private: channel.is_private,
                    author_device_id: author_device_id.0.clone(),
                    author_display_name,
                    author_avatar_id,
                    physical_ms: *physical_ms,
                    body: hit.markdown,
                    body_char_count: hit.markdown_char_count,
                    body_truncated: hit.markdown_truncated,
                })
            })
            .collect();
        hits.sort_by(|left, right| {
            right
                .physical_ms
                .cmp(&left.physical_ms)
                .then_with(|| left.event_id.cmp(&right.event_id))
                .then_with(|| left.message_id.cmp(&right.message_id))
        });
        Ok(SearchedWorkspace::bounded(
            workspace_id,
            query,
            hits,
            raw_candidate_count,
            has_more_raw_candidates,
        ))
    }

    pub(crate) fn reindex_workspace_search_if_key_available(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<(), RuntimeError> {
        let workspace_key = self.load_workspace_key(workspace_id)?;
        if workspace_key.is_some() || self.has_openmls_group_state(workspace_id) {
            self.reindex_workspace_search_with_key(workspace_id, workspace_key.as_ref())?;
        }
        Ok(())
    }

    pub(crate) fn reindex_workspace_search_with_key(
        &self,
        workspace_id: &WorkspaceId,
        workspace_key: Option<&WorkspaceKey>,
    ) -> Result<IndexedWorkspaceSearch, RuntimeError> {
        let before_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        let events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let events = verified_local_events_for_runtime(&events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        let physical_ms_by_event_id = events
            .iter()
            .map(|event| (&event.event_id, event.event.timestamp.physical_ms))
            .collect::<HashMap<_, _>>();

        let mut entries = Vec::new();
        for message in state.messages.values() {
            if message.deleted {
                continue;
            }
            if !state.channel_accessible_to(&message.channel_id, self.identity.device_id()) {
                continue;
            }

            let markdown = if let Some(sealed_markdown) = message.sealed_markdown.as_ref() {
                let Some(content_key) = self.content_key_for_materialized_payload(
                    workspace_id,
                    &message.channel_id,
                    &state,
                    workspace_key,
                    &sealed_markdown.key_id,
                )?
                else {
                    continue;
                };
                open_message_markdown(
                    content_key.content_key(),
                    sealed_markdown,
                    workspace_id,
                    &message.channel_id,
                    &message.message_id,
                )?
            } else {
                message.markdown.clone()
            };
            if markdown.trim().is_empty() {
                continue;
            }

            entries.push(SearchIndexEntry {
                channel_id: message.channel_id.clone(),
                message_id: message.message_id.clone(),
                event_id: message.author_event_id.clone(),
                physical_ms: physical_ms_by_event_id
                    .get(&message.author_event_id)
                    .copied()
                    .unwrap_or_default(),
                markdown,
            });
        }

        let index = self.open_search_index()?;
        let after_event_ids = self.store.list_event_ids_for_workspace(&workspace_id.0)?;
        if after_event_ids == before_event_ids {
            let watermark = self.compute_search_watermark(workspace_id, &after_event_ids);
            index.replace_workspace_messages_with_watermark(
                workspace_id,
                &entries,
                watermark.event_count as u64,
                &watermark.ordered_event_inventory_blake3,
            )?;
            self.record_search_watermark(&watermark);
        } else {
            index.replace_workspace_messages(workspace_id, &entries)?;
            self.clear_search_watermark(workspace_id);
        }
        let indexed_message_count = entries.len();

        Ok(IndexedWorkspaceSearch {
            workspace_id: workspace_id.0.clone(),
            indexed_message_count,
        })
    }

    fn compute_search_watermark(
        &self,
        workspace_id: &WorkspaceId,
        ordered_event_ids: &[EventId],
    ) -> SearchWatermarkEntry {
        SearchWatermarkEntry {
            workspace_id: workspace_id.0.clone(),
            reader_device_id: self.identity.device_id().0.clone(),
            event_count: ordered_event_ids.len(),
            ordered_event_inventory_blake3: ordered_event_inventory_fingerprint(ordered_event_ids),
        }
    }

    fn search_watermark_matches(
        &self,
        workspace_id: &WorkspaceId,
        expected: &SearchWatermarkEntry,
    ) -> bool {
        let _guard = SEARCH_WATERMARK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Ok(cache) = self.read_search_watermark_cache() else {
            return false;
        };
        cache
            .workspaces
            .iter()
            .any(|entry| entry.workspace_id == workspace_id.0 && entry == expected)
    }

    fn advance_search_watermark_after_local_mutation(
        &self,
        workspace_id: &WorkspaceId,
        was_indexed: bool,
    ) {
        if !was_indexed {
            self.clear_search_watermark(workspace_id);
            return;
        }
        let Ok(event_ids) = self.store.list_event_ids_for_workspace(&workspace_id.0) else {
            self.clear_search_watermark(workspace_id);
            return;
        };
        let Some((_last, prior_event_ids)) = event_ids.split_last() else {
            self.clear_search_watermark(workspace_id);
            return;
        };
        let expected_prior = self.compute_search_watermark(workspace_id, prior_event_ids);
        let updated = self.compute_search_watermark(workspace_id, &event_ids);
        let _guard = SEARCH_WATERMARK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut cache = self.read_search_watermark_cache().unwrap_or_default();
        let matches_prior = cache
            .workspaces
            .iter()
            .any(|entry| entry.workspace_id == workspace_id.0 && entry == &expected_prior);
        cache
            .workspaces
            .retain(|entry| entry.workspace_id != workspace_id.0);
        if matches_prior {
            cache.workspaces.push(updated);
            while cache.workspaces.len() > SEARCH_WATERMARK_MAX_WORKSPACES {
                cache.workspaces.remove(0);
            }
        }
        self.write_search_watermark_cache(&mut cache);
    }

    fn record_search_watermark(&self, entry: &SearchWatermarkEntry) {
        let _guard = SEARCH_WATERMARK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut cache = self.read_search_watermark_cache().unwrap_or_default();
        cache
            .workspaces
            .retain(|existing| existing.workspace_id != entry.workspace_id);
        cache.workspaces.push(entry.clone());
        while cache.workspaces.len() > SEARCH_WATERMARK_MAX_WORKSPACES {
            cache.workspaces.remove(0);
        }
        self.write_search_watermark_cache(&mut cache);
    }

    fn clear_search_watermark(&self, workspace_id: &WorkspaceId) {
        let _guard = SEARCH_WATERMARK_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Ok(mut cache) = self.read_search_watermark_cache() else {
            return;
        };
        let before = cache.workspaces.len();
        cache
            .workspaces
            .retain(|entry| entry.workspace_id != workspace_id.0);
        if cache.workspaces.len() != before {
            self.write_search_watermark_cache(&mut cache);
        }
    }

    fn read_search_watermark_cache(&self) -> Result<SearchWatermarkCache, RuntimeError> {
        let path = self.search_watermark_cache_path();
        if !is_regular_or_absent_cache_file(&path)? {
            return Ok(SearchWatermarkCache::default());
        }
        let Some(bytes) = read_local_metadata_file_with_limit(
            &path,
            SEARCH_WATERMARK_MAX_BYTES,
            "search watermarks",
        )?
        else {
            return Ok(SearchWatermarkCache::default());
        };
        let cache = serde_json::from_slice::<SearchWatermarkCache>(&bytes)?;
        if cache.schema_version != SEARCH_WATERMARK_SCHEMA_VERSION
            || cache.workspaces.len() > SEARCH_WATERMARK_MAX_WORKSPACES
        {
            return Ok(SearchWatermarkCache::default());
        }
        Ok(cache)
    }

    fn write_search_watermark_cache(&self, cache: &mut SearchWatermarkCache) {
        let path = self.search_watermark_cache_path();
        if !is_regular_or_absent_cache_file(&path).unwrap_or(false) {
            return;
        }
        let bytes = loop {
            let Ok(bytes) = serde_json::to_vec(cache) else {
                return;
            };
            if bytes.len() < SEARCH_WATERMARK_MAX_BYTES {
                break bytes;
            }
            if cache.workspaces.len() <= 1 {
                return;
            }
            cache.workspaces.remove(0);
        };
        let _ = write_derived_cache_file(&path, &bytes);
    }

    fn search_watermark_cache_path(&self) -> std::path::PathBuf {
        self.paths.data_dir.join(SEARCH_WATERMARK_FILE)
    }
}

fn ordered_event_inventory_fingerprint(event_ids: &[EventId]) -> String {
    let mut hasher = blake3::Hasher::new();
    for event_id in event_ids {
        hasher.update(&(event_id.0.len() as u64).to_le_bytes());
        hasher.update(event_id.0.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

fn is_regular_or_absent_cache_file(path: &Path) -> Result<bool, RuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(!metadata.file_type().is_symlink() && metadata.file_type().is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}
