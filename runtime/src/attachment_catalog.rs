use std::collections::{BTreeMap, HashMap};

use chaft_core::WorkspaceState;
use chaft_types::{ChannelId, HybridTimestamp, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{
    LocalRuntime, RuntimeError, validate_channel_id_reference, validate_workspace_id_reference,
};

const ROOM_FILE_PAGE_SIZE: usize = 32;
const FILE_QUERY_MAX_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomFileCursor {
    timestamp: HybridTimestamp,
    event_id: String,
    slot: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomFileEntry {
    pub message_id: String,
    pub attachment_id: String,
    pub blob_hash: String,
    pub display_name: String,
    pub media_type: String,
    pub byte_len: u64,
    pub local_blob_available: bool,
    pub sent_at_ms: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomFilePage {
    pub files: Vec<RoomFileEntry>,
    pub next_cursor: Option<RoomFileCursor>,
}

impl LocalRuntime {
    /// Reads one page of authorized room files from locally materialized history.
    pub fn room_file_page(
        &self,
        workspace_id: &WorkspaceId,
        channel_id: &ChannelId,
        query: &str,
        before: Option<&RoomFileCursor>,
    ) -> Result<RoomFilePage, RuntimeError> {
        validate_workspace_id_reference(workspace_id)?;
        validate_channel_id_reference(channel_id)?;
        if query.len() > FILE_QUERY_MAX_BYTES {
            return Err(RuntimeError::SearchQueryTooLarge {
                actual_bytes: query.len(),
                max_bytes: FILE_QUERY_MAX_BYTES,
            });
        }
        let query = query.trim().to_lowercase();
        let events = self.materialized_workspace_events(workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        self.require_local_channel_access_in_state(&state, channel_id)?;
        let timestamps = events
            .iter()
            .map(|event| (&event.event_id, event.event.timestamp))
            .collect::<HashMap<_, _>>();
        let mut window = BTreeMap::new();
        for message in state.messages.values().filter(|message| {
            message.channel_id == *channel_id && !message.deleted && !message.attachments.is_empty()
        }) {
            let Some(timestamp) = timestamps.get(&message.author_event_id) else {
                continue;
            };
            for (slot, attachment) in message.attachments.iter().enumerate() {
                if !query.is_empty() && !attachment.display_name.to_lowercase().contains(&query) {
                    continue;
                }
                let cursor = RoomFileCursor {
                    timestamp: *timestamp,
                    event_id: message.author_event_id.0.clone(),
                    slot,
                };
                if before.is_some_and(|before| cursor >= *before) {
                    continue;
                }
                window.insert(cursor, (&message.message_id, attachment));
                if window.len() > ROOM_FILE_PAGE_SIZE + 1 {
                    let _ = window.pop_first();
                }
            }
        }
        let has_more = window.len() > ROOM_FILE_PAGE_SIZE;
        if has_more {
            let _ = window.pop_first();
        }
        let next_cursor = has_more
            .then(|| window.first_key_value().map(|(cursor, _)| cursor.clone()))
            .flatten();
        let blob_store = self.open_blob_store()?;
        let files = window
            .into_iter()
            .rev()
            .map(|(cursor, (message_id, attachment))| RoomFileEntry {
                message_id: message_id.0.clone(),
                attachment_id: attachment.attachment_id.clone(),
                blob_hash: attachment.blob_hash.clone(),
                display_name: attachment.display_name.clone(),
                media_type: attachment.media_type.clone(),
                byte_len: attachment.byte_len,
                local_blob_available: blob_store
                    .has_complete_blob(&attachment.blob_hash)
                    .unwrap_or(false),
                sent_at_ms: cursor.timestamp.physical_ms,
            })
            .collect();
        Ok(RoomFilePage { files, next_cursor })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chaft_types::MessageId;
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn room_catalog_pages_local_history_and_filters_filenames() {
        let runtime_dir = tempdir().unwrap();
        let files_dir = tempdir().unwrap();
        let runtime = LocalRuntime::open(runtime_dir.path(), None).unwrap();
        let created = runtime.create_workspace("File catalog", "general").unwrap();
        let workspace = WorkspaceId(created.workspace_id);
        let channel = ChannelId(created.channel_id);
        let private = runtime
            .create_channel(workspace.clone(), "private room", true)
            .unwrap();
        let private_file = files_dir.path().join("other room.txt");
        fs::write(&private_file, b"independent attachment").unwrap();
        runtime
            .send_message_with_attachment_file(
                workspace.clone(),
                ChannelId(private.channel_id),
                "Private message",
                &private_file,
                "text/plain",
            )
            .unwrap();
        for offset in 0..ROOM_FILE_PAGE_SIZE + 2 {
            let source = files_dir.path().join(format!("report-{offset:02}.txt"));
            fs::write(&source, b"room file").unwrap();
            runtime
                .send_message_with_attachment_file(
                    workspace.clone(),
                    channel.clone(),
                    "",
                    &source,
                    "text/plain",
                )
                .unwrap();
        }
        let first = runtime
            .room_file_page(&workspace, &channel, "", None)
            .unwrap();
        assert_eq!(first.files.len(), ROOM_FILE_PAGE_SIZE);
        assert_eq!(first.files[0].display_name, "report-33.txt");
        assert!(first.files.iter().all(|file| file.local_blob_available));
        runtime
            .delete_message(
                workspace.clone(),
                MessageId(first.files.last().unwrap().message_id.clone()),
            )
            .unwrap();
        let more = runtime
            .room_file_page(&workspace, &channel, "", first.next_cursor.as_ref())
            .unwrap();
        assert_eq!(more.files.len(), 2);
        assert_eq!(more.files[0].display_name, "report-01.txt");
        assert_eq!(more.files[1].display_name, "report-00.txt");
        assert!(more.next_cursor.is_none());
        let matched = runtime
            .room_file_page(&workspace, &channel, "REPORT-00", None)
            .unwrap();
        assert_eq!(matched.files.len(), 1);
        assert_eq!(matched.files[0].message_id, more.files[1].message_id);
        assert!(
            runtime
                .room_file_page(&workspace, &channel, "other room", None)
                .unwrap()
                .files
                .is_empty()
        );
    }
}
