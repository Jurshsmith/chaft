use chaft_core::WorkspaceState;
use chaft_types::{ChannelId, MessageId, WorkspaceId};
use serde::Serialize;

use crate::{
    LocalRuntime, RuntimeError, validate_channel_id_reference, validate_workspace_id_reference,
};

const REACTION_PAGE_SIZE: usize = 24;
const NAMES_PER_REACTION: usize = 12;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageReactionPage {
    pub groups: Vec<MessageReactionGroup>,
    pub next_offset: Option<usize>,
    pub total_groups: usize,
    pub total_reactions: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageReactionGroup {
    pub reaction: String,
    pub count: u32,
    pub mine: bool,
    pub names: Vec<String>,
    pub unlisted_count: u32,
}

impl LocalRuntime {
    /// Reads reactions on one message in a room the local identity can access.
    pub fn workspace_message_reaction_page(
        &self,
        workspace_id: WorkspaceId,
        channel_id: ChannelId,
        message_id: MessageId,
        offset: usize,
    ) -> Result<MessageReactionPage, RuntimeError> {
        validate_workspace_id_reference(&workspace_id)?;
        validate_channel_id_reference(&channel_id)?;
        let events = self.materialized_workspace_events(&workspace_id)?;
        let mut state = WorkspaceState::new(workspace_id.clone());
        state.apply_batch(&events)?;
        self.require_local_channel_access_in_state(&state, &channel_id)?;

        let message = Self::message_view_from_state(&state, &workspace_id, &message_id)?;
        if message.deleted || message.channel_id != channel_id {
            return Err(RuntimeError::MessageNotFound {
                workspace_id,
                message_id,
            });
        }
        let own_reactions = message.reactions_for_device(self.device_id());
        let mut rows = message
            .reactions
            .iter()
            .map(|(reaction, count)| {
                (
                    reaction,
                    count,
                    own_reactions.binary_search(reaction).is_ok(),
                )
            })
            .collect::<Vec<_>>();
        rows.sort_unstable_by(|left, right| {
            right
                .2
                .cmp(&left.2)
                .then_with(|| right.1.cmp(left.1))
                .then_with(|| left.0.cmp(right.0))
        });
        let total_groups = rows.len();
        let total_reactions = rows.iter().map(|(_, count, _)| u64::from(**count)).sum();
        let next_offset = offset.saturating_add(REACTION_PAGE_SIZE);
        let groups = rows
            .into_iter()
            .skip(offset)
            .take(REACTION_PAGE_SIZE)
            .map(|(reaction, count, mine)| {
                let mut authors = message.reaction_author_device_ids(reaction);
                if mine {
                    authors.sort_by_key(|id| id != self.device_id());
                }
                let names = authors
                    .iter()
                    .take(NAMES_PER_REACTION)
                    .map(|id| {
                        if id == self.device_id() {
                            return "You".to_owned();
                        }
                        state
                            .profiles
                            .get(id)
                            .map(|profile| profile.display_name.trim())
                            .filter(|name| !name.is_empty())
                            .unwrap_or("Unnamed teammate")
                            .to_owned()
                    })
                    .collect::<Vec<_>>();
                MessageReactionGroup {
                    reaction: reaction.clone(),
                    count: *count,
                    mine,
                    unlisted_count: count.saturating_sub(names.len() as u32),
                    names,
                }
            })
            .collect();
        Ok(MessageReactionPage {
            groups,
            next_offset: (next_offset < total_groups).then_some(next_offset),
            total_groups,
            total_reactions,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chaft_types::WorkspaceRole;

    #[test]
    fn reaction_pages_include_counts_and_names_beyond_the_timeline_preview() {
        let temp = tempfile::tempdir().unwrap();
        let other_dir = tempfile::tempdir().unwrap();
        let owner = LocalRuntime::open(temp.path(), None).unwrap();
        let resident = LocalRuntime::open(other_dir.path(), None).unwrap();
        let created = owner.create_workspace("Reactions", "general").unwrap();
        let workspace = WorkspaceId(created.workspace_id);
        let channel = ChannelId(created.channel_id);
        let other_channel = ChannelId(
            owner
                .create_channel(workspace.clone(), "Elsewhere", false)
                .unwrap()
                .channel_id,
        );
        owner
            .invite_member(
                workspace.clone(),
                resident.device_id().clone(),
                WorkspaceRole::Member,
            )
            .unwrap();
        let participant =
            LocalRuntime::open(temp.path(), Some(resident.paths().identity_file.clone())).unwrap();
        participant
            .update_device_profile(workspace.clone(), "Ada")
            .unwrap();
        let message = MessageId(
            owner
                .send_message(workspace.clone(), channel.clone(), "Review reactions")
                .unwrap()
                .message_id,
        );
        for index in 0..26 {
            participant
                .add_reaction(
                    workspace.clone(),
                    message.clone(),
                    format!("reaction-{index:02}"),
                )
                .unwrap();
        }
        owner
            .add_reaction(workspace.clone(), message.clone(), "reaction-25")
            .unwrap();

        let first = owner
            .workspace_message_reaction_page(workspace.clone(), channel.clone(), message.clone(), 0)
            .unwrap();
        assert_eq!(first.groups.len(), REACTION_PAGE_SIZE);
        assert_eq!(first.total_groups, 26);
        assert_eq!(first.total_reactions, 27);
        assert_eq!(first.groups[0].reaction, "reaction-25");
        assert_eq!(first.groups[0].count, 2);
        assert_eq!(first.groups[0].names, ["You", "Ada"]);
        assert!(first.groups[0].mine);
        let last = owner
            .workspace_message_reaction_page(
                workspace.clone(),
                channel.clone(),
                message.clone(),
                first.next_offset.unwrap(),
            )
            .unwrap();
        assert_eq!(last.groups.len(), 2);
        assert!(last.next_offset.is_none());
        assert!(!last.groups[0].mine);
        assert!(
            owner
                .workspace_message_reaction_page(
                    workspace.clone(),
                    other_channel,
                    message.clone(),
                    0
                )
                .is_err()
        );

        owner
            .remove_reaction(workspace.clone(), message.clone(), "reaction-25")
            .unwrap();
        let updated = owner
            .workspace_message_reaction_page(workspace, channel, message, 0)
            .unwrap();
        assert_eq!(updated.total_reactions, 26);
    }
}
