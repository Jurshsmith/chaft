use std::collections::HashMap;

use chaft_app::{UnreadNotificationEvent, WorkspaceChannelPage};
use chaft_core::WorkspaceState;
use chaft_types::{SignedEvent, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{LocalRuntime, RuntimeError, verified_local_events_for_runtime};

pub(crate) const MAX_WORKSPACE_SUMMARY_PAGE_ROWS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWorkspaceSummary {
    pub workspace_id: String,
    pub name: String,
    pub channel_count: usize,
    pub member_count: usize,
    pub event_count: usize,
    pub has_workspace_key: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    pub unread_count: u32,
    pub unread_channels: Vec<LocalWorkspaceUnreadChannelSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWorkspaceUnreadChannelSummary {
    pub channel_id: String,
    pub unread_count: u32,
    pub archived: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_notification_events: Vec<UnreadNotificationEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWorkspaceSummaryPage {
    pub start_index: usize,
    pub item_count: usize,
    pub total_count: usize,
    pub has_more_before: bool,
    pub has_more_after: bool,
    pub workspaces: Vec<LocalWorkspaceSummary>,
}

impl LocalRuntime {
    pub fn list_workspaces(&self) -> Result<Vec<LocalWorkspaceSummary>, RuntimeError> {
        let total_count = self.store.count_workspaces()?;
        let mut workspaces = Vec::with_capacity(total_count.min(MAX_WORKSPACE_SUMMARY_PAGE_ROWS));
        let mut start_index = 0usize;

        while start_index < total_count {
            let page = self.list_workspace_page_uncapped(
                start_index,
                (total_count - start_index).min(MAX_WORKSPACE_SUMMARY_PAGE_ROWS),
            )?;
            let item_count = page.item_count;
            workspaces.extend(page.workspaces);
            if item_count == 0 {
                break;
            }
            start_index = start_index.saturating_add(item_count);
        }

        Ok(workspaces)
    }

    pub fn list_workspace_page(
        &self,
        start_index: usize,
        limit: usize,
    ) -> Result<LocalWorkspaceSummaryPage, RuntimeError> {
        self.list_workspace_page_uncapped(start_index, limit.min(MAX_WORKSPACE_SUMMARY_PAGE_ROWS))
    }

    fn list_workspace_page_uncapped(
        &self,
        start_index: usize,
        limit: usize,
    ) -> Result<LocalWorkspaceSummaryPage, RuntimeError> {
        let total_count = self.store.count_workspaces()?;
        let start_index = start_index.min(total_count);
        let end_index = start_index.saturating_add(limit).min(total_count);
        let workspace_ids = self
            .store
            .list_workspace_ids_page(start_index, end_index - start_index)?;
        let mut summaries = Vec::new();
        for workspace_id in workspace_ids {
            let workspace_id = WorkspaceId(workspace_id);
            let event_count = self.store.count_events_for_workspace(&workspace_id.0)?;
            let events = self
                .store
                .list_servable_events_for_workspace(&workspace_id.0)?;
            summaries.push(self.local_workspace_summary(&workspace_id, &events, event_count)?);
        }
        Ok(LocalWorkspaceSummaryPage {
            start_index,
            item_count: summaries.len(),
            total_count,
            has_more_before: start_index > 0,
            has_more_after: end_index < total_count,
            workspaces: summaries,
        })
    }

    fn local_workspace_summary(
        &self,
        workspace_id: &WorkspaceId,
        events: &[SignedEvent],
        event_count: usize,
    ) -> Result<LocalWorkspaceSummary, RuntimeError> {
        let verified_events = verified_local_events_for_runtime(events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&verified_events)?;
        if state.deleted {
            return Ok(LocalWorkspaceSummary {
                workspace_id: workspace_id.0.clone(),
                name: state.name.unwrap_or_else(|| "Chaft".to_owned()),
                channel_count: 0,
                member_count: state.members.len(),
                event_count,
                has_workspace_key: self.workspace_key_path(workspace_id).exists(),
                deleted: true,
                unread_count: 0,
                unread_channels: Vec::new(),
            });
        }
        let channel_count = state
            .channels
            .values()
            .filter(|channel| {
                state.channel_accessible_to(&channel.channel_id, self.identity.device_id())
            })
            .count();
        let channel_page = WorkspaceChannelPage::from_state_report_for_device_and_body_overrides(
            &state,
            &report,
            &verified_events,
            self.identity.device_id(),
            &HashMap::new(),
            0,
            usize::MAX,
        );
        let unread_channels = channel_page
            .channels
            .into_iter()
            .filter(|channel| channel.unread_count > 0)
            .map(|channel| LocalWorkspaceUnreadChannelSummary {
                channel_id: channel.channel_id,
                unread_count: channel.unread_count,
                archived: channel.archived,
                name: channel.name,
                is_private: channel.is_private,
                unread_notification_events: channel.unread_notification_events,
            })
            .collect::<Vec<_>>();
        let unread_count = unread_channels
            .iter()
            .filter(|channel| !channel.archived)
            .fold(0u32, |total, channel| {
                total.saturating_add(channel.unread_count)
            });

        Ok(LocalWorkspaceSummary {
            workspace_id: workspace_id.0.clone(),
            name: state.name.clone().unwrap_or_else(|| "Chaft".to_owned()),
            channel_count,
            member_count: state.members.len(),
            event_count,
            has_workspace_key: self.workspace_key_path(workspace_id).exists(),
            deleted: false,
            unread_count,
            unread_channels,
        })
    }
}
