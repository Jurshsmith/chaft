use anyhow::{Result, anyhow};
use chaft_net::ChaftTransport;
use chaft_runtime::{
    ChannelKeyExport, PublishPeerEndpointRequest, WorkspaceKeyExport, WorkspaceRecoveryBundle,
};
use clap::Parser;

mod secret_input;

use secret_input::TerminalPrompter;

mod args_helpers;
mod cli_args;
mod peer_transport;
mod update_feed_cli;
use args_helpers::*;
use cli_args::*;
use peer_transport::*;
use update_feed_cli::*;

#[cfg(windows)]
fn main() -> Result<()> {
    std::thread::Builder::new()
        .name("chaft-cli".to_string())
        .stack_size(WINDOWS_CLI_STACK_BYTES)
        .spawn(run_cli)?
        .join()
        .map_err(|_| anyhow!("chaft-cli worker thread panicked"))?
}

#[cfg(not(windows))]
fn main() -> Result<()> {
    run_cli()
}

fn print_version_json() -> Result<()> {
    let payload = serde_json::json!({
        "name": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "storageFormatVersion": chaft_runtime::CURRENT_STORAGE_FORMAT_VERSION,
        "minReaderStorageFormatVersion": chaft_runtime::CURRENT_MIN_READER_STORAGE_FORMAT_VERSION,
        "openmlsStorageVersion": chaft_runtime::CURRENT_OPENMLS_STORAGE_VERSION,
    });
    println!("{}", serde_json::to_string_pretty(&payload)?);
    Ok(())
}

#[tokio::main]
async fn run_cli() -> Result<()> {
    let mut cli = Cli::parse();
    if matches!(cli.command, Command::Version) {
        return print_version_json();
    }
    if let Command::UpdateFeed { ref action } = cli.command {
        return run_update_feed_command(action);
    }
    validate_secret_source_selection(&cli)?;
    let data_dir = checked_cli_path_arg(cli.data_dir.clone(), "data directory")?;
    let identity_file = checked_optional_cli_path_arg(cli.identity_file.clone(), "identity file")?;
    let identity_passphrase_file = checked_optional_cli_path_arg(
        cli.identity_passphrase_file.clone(),
        "identity passphrase file",
    )?;
    if cli.identity_passphrase.is_some() {
        eprintln!(
            "warning: --identity-passphrase is deprecated; use --identity-passphrase-prompt, --identity-passphrase-stdin, or --identity-passphrase-file"
        );
    }
    let mut stdin = std::io::stdin().lock();
    let mut prompter = TerminalPrompter;
    cli.identity_passphrase = secret_input::resolve_identity_passphrase(
        cli.identity_passphrase.take(),
        cli.identity_passphrase_prompt,
        cli.identity_passphrase_stdin,
        identity_passphrase_file.as_deref(),
        &mut stdin,
        &mut prompter,
    )?;
    drop(stdin);

    match cli.command {
        Command::DeviceId => {
            let identity = resolve_identity(
                &data_dir,
                identity_file.as_deref(),
                cli.identity_passphrase.as_deref(),
            )?;
            println!("{}", identity.device_id().0);
        }
        Command::Paths => {
            let paths = checked_runtime_paths(&data_dir, identity_file.clone())?;
            println!("{}", serde_json::to_string_pretty(&paths)?);
        }
        Command::ListWorkspaces => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let workspaces = runtime.list_workspaces()?;
            println!("{}", serde_json::to_string_pretty(&workspaces)?);
        }
        Command::InitWorkspace {
            name,
            channel,
            access_policy,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let created =
                runtime.create_workspace_with_access_policy(name, channel, access_policy.into())?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::UpdateWorkspaceAccessPolicy {
            workspace_id,
            access_policy,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let created = runtime.update_workspace_access_policy(
                workspace_id_arg(workspace_id)?,
                access_policy.into(),
            )?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::CreateChannel {
            workspace_id,
            name,
            is_private,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let created =
                runtime.create_channel(workspace_id_arg(workspace_id)?, name, is_private)?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::ArchiveChannel {
            workspace_id,
            channel_id,
            restore,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated = runtime.update_channel_archive(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                !restore,
            )?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::UpdateDeviceProfile {
            workspace_id,
            display_name,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated =
                runtime.update_device_profile(workspace_id_arg(workspace_id)?, display_name)?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::PublishDeviceKeyPackage {
            workspace_id,
            protocol,
            key_package_file,
        } => {
            let key_package_file =
                checked_cli_path_arg(key_package_file, "device key package file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let published = runtime.publish_device_key_package(
                workspace_id_arg(workspace_id)?,
                protocol,
                read_device_key_package_file(&key_package_file)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::PublishPeerEndpoint {
            workspace_id,
            endpoint_id,
            endpoint,
            transport,
            is_backup_peer,
            expires_at_ms,
            replica_storage_class,
            replica_retention_hint,
        } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let (endpoint_id, endpoint, transport) =
                normalize_peer_endpoint_hint_inputs(endpoint_id, endpoint, transport)?;
            let replica_storage_class =
                parse_optional_replica_storage_class(replica_storage_class)?;
            let replica_retention_hint =
                normalize_optional_replica_retention_hint(replica_retention_hint)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let published = runtime.publish_peer_endpoint_with_replica_capability(
                PublishPeerEndpointRequest {
                    workspace_id,
                    endpoint_id,
                    endpoint,
                    transport,
                    is_backup_peer,
                    expires_at_ms,
                    replica_storage_class,
                    replica_retention_hint,
                },
            )?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::PublishOpenMlsDeviceKeyPackage { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let published =
                runtime.publish_openmls_device_key_package(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::CreateOpenMlsWorkspaceGroup { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let created =
                runtime.create_openmls_workspace_group(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::AddOpenMlsWorkspaceGroupMember {
            workspace_id,
            key_package_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let added = runtime.add_openmls_workspace_group_member(
                workspace_id_arg(workspace_id)?,
                device_key_package_id_arg(key_package_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&added)?);
        }
        Command::RemoveOpenMlsWorkspaceGroupMember {
            workspace_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_openmls_workspace_group_member(
                workspace_id_arg(workspace_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::JoinOpenMlsWorkspaceGroup {
            workspace_id,
            source_event_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let joined = runtime.join_openmls_workspace_group(
                workspace_id_arg(workspace_id)?,
                source_event_id_arg(source_event_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&joined)?);
        }
        Command::UpdateOpenMlsWorkspaceGroup { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated =
                runtime.update_openmls_workspace_group(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::UpdateWorkspaceOpenMlsGroups { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated =
                runtime.update_workspace_openmls_groups(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::RotateWorkspaceForSuspectedCompromise { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let rotated = runtime
                .rotate_workspace_for_suspected_compromise(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&rotated)?);
        }
        Command::DetectCompromise { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let report =
                runtime.detect_workspace_compromise_signals(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::RespondCompromise { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let response =
                runtime.respond_to_workspace_compromise_signals(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        Command::ApplyOpenMlsWorkspaceGroupCommits {
            workspace_id,
            source_event_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let applied = runtime.apply_openmls_workspace_group_commits(
                workspace_id_arg(workspace_id)?,
                source_event_id_arg(source_event_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&applied)?);
        }
        Command::CreateOpenMlsChannelGroup {
            workspace_id,
            channel_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let created = runtime.create_openmls_channel_group(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::AddOpenMlsChannelGroupMember {
            workspace_id,
            channel_id,
            key_package_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let added = runtime.add_openmls_channel_group_member(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_key_package_id_arg(key_package_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&added)?);
        }
        Command::RemoveOpenMlsChannelGroupMember {
            workspace_id,
            channel_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_openmls_channel_group_member(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::JoinOpenMlsChannelGroup {
            workspace_id,
            channel_id,
            source_event_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let joined = runtime.join_openmls_channel_group(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                source_event_id_arg(source_event_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&joined)?);
        }
        Command::UpdateOpenMlsChannelGroup {
            workspace_id,
            channel_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated = runtime.update_openmls_channel_group(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::ApplyOpenMlsChannelGroupCommits {
            workspace_id,
            channel_id,
            source_event_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let applied = runtime.apply_openmls_channel_group_commits(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                source_event_id_arg(source_event_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&applied)?);
        }
        Command::SendMessage {
            workspace_id,
            channel_id,
            reply_to,
            text,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let workspace_id = workspace_id_arg(workspace_id)?;
            let channel_id = channel_id_arg(channel_id)?;
            let created = if let Some(reply_to) = reply_to {
                runtime.send_message_reply(
                    workspace_id,
                    channel_id,
                    message_id_arg(reply_to)?,
                    text,
                )?
            } else {
                runtime.send_message(workspace_id, channel_id, text)?
            };
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::SendAttachment {
            workspace_id,
            channel_id,
            reply_to,
            text,
            file,
            media_type,
        } => {
            let file = checked_cli_path_arg(file, "attachment file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let workspace_id = workspace_id_arg(workspace_id)?;
            let channel_id = channel_id_arg(channel_id)?;
            let created = runtime.send_message_with_attachment_file_reply(
                workspace_id,
                channel_id,
                reply_to.map(message_id_arg).transpose()?,
                text,
                file,
                media_type,
            )?;
            println!("{}", serde_json::to_string_pretty(&created)?);
        }
        Command::SaveAttachment {
            workspace_id,
            message_id,
            attachment_id,
            blob_hash,
            output,
        } => {
            let attachment_selector = match (attachment_id, blob_hash) {
                (Some(attachment_id), None) => attachment_id,
                (None, Some(blob_hash)) => blob_hash,
                (None, None) => {
                    return Err(anyhow!(
                        "save-attachment requires --attachment-id or legacy --blob-hash"
                    ));
                }
                (Some(_), Some(_)) => {
                    return Err(anyhow!(
                        "save-attachment accepts only one selector: --attachment-id or --blob-hash"
                    ));
                }
            };
            let output = checked_cli_path_arg(output, "attachment output file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let saved = runtime.save_attachment_to_file(
                workspace_id_arg(workspace_id)?,
                message_id_arg(message_id)?,
                attachment_selector,
                output,
            )?;
            println!("{}", serde_json::to_string_pretty(&saved)?);
        }
        Command::ExportPortableWorkspace {
            workspace_id,
            output,
        } => {
            let output = checked_cli_path_arg(output, "portable export output file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let exported = runtime
                .export_portable_workspace_archive(workspace_id_arg(workspace_id)?, output)?;
            println!("{}", serde_json::to_string_pretty(&exported)?);
        }
        Command::PruneBlobs => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let pruned = runtime.prune_unreferenced_blobs()?;
            println!("{}", serde_json::to_string_pretty(&pruned)?);
        }
        Command::EditMessage {
            workspace_id,
            message_id,
            text,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let edited = runtime.edit_message(
                workspace_id_arg(workspace_id)?,
                message_id_arg(message_id)?,
                text,
            )?;
            println!("{}", serde_json::to_string_pretty(&edited)?);
        }
        Command::DeleteMessage {
            workspace_id,
            message_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let deleted = runtime
                .delete_message(workspace_id_arg(workspace_id)?, message_id_arg(message_id)?)?;
            println!("{}", serde_json::to_string_pretty(&deleted)?);
        }
        Command::AddReaction {
            workspace_id,
            message_id,
            reaction,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let added = runtime.add_reaction(
                workspace_id_arg(workspace_id)?,
                message_id_arg(message_id)?,
                reaction,
            )?;
            println!("{}", serde_json::to_string_pretty(&added)?);
        }
        Command::RemoveReaction {
            workspace_id,
            message_id,
            reaction,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_reaction(
                workspace_id_arg(workspace_id)?,
                message_id_arg(message_id)?,
                reaction,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::MarkChannelRead {
            workspace_id,
            channel_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let marked = runtime
                .mark_channel_read(workspace_id_arg(workspace_id)?, channel_id_arg(channel_id)?)?;
            println!("{}", serde_json::to_string_pretty(&marked)?);
        }
        Command::InviteMember {
            workspace_id,
            device_id,
            role,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let invited = runtime.invite_member(
                workspace_id_arg(workspace_id)?,
                device_id_arg(device_id)?,
                role.into(),
            )?;
            println!("{}", serde_json::to_string_pretty(&invited)?);
        }
        Command::RecordJoinRequest {
            workspace_id,
            request_id,
            device_id,
            display_name,
            note,
            source_type,
            source_invite_id,
            source_display_name,
            source_approval_policy,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let recorded = runtime.record_workspace_join_request(
                workspace_id_arg(workspace_id)?,
                request_id,
                device_id_arg(device_id)?,
                display_name,
                note,
                source_type,
                source_invite_id,
                source_display_name,
                source_approval_policy,
            )?;
            println!("{}", serde_json::to_string_pretty(&recorded)?);
        }
        Command::RecordInvite {
            workspace_id,
            invite_id,
            device_id,
            display_name,
            role,
            request_id,
            expires_at,
            approval_policy,
            sync_expectation,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let recorded = runtime.record_workspace_invite(
                workspace_id_arg(workspace_id)?,
                invite_id,
                device_id_arg(device_id)?,
                display_name,
                role.into(),
                request_id,
                expires_at,
                approval_policy,
                sync_expectation,
            )?;
            println!("{}", serde_json::to_string_pretty(&recorded)?);
        }
        Command::ResolveInvite {
            workspace_id,
            invite_id,
            resolution,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let resolved = runtime.resolve_workspace_invite(
                workspace_id_arg(workspace_id)?,
                invite_id,
                resolution.into(),
            )?;
            println!("{}", serde_json::to_string_pretty(&resolved)?);
        }
        Command::ResolveJoinRequest {
            workspace_id,
            request_id,
            resolution,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let resolved = runtime.resolve_workspace_join_request(
                workspace_id_arg(workspace_id)?,
                request_id,
                resolution.into(),
            )?;
            println!("{}", serde_json::to_string_pretty(&resolved)?);
        }
        Command::UpdateMemberRole {
            workspace_id,
            device_id,
            role,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let updated = runtime.update_member_role(
                workspace_id_arg(workspace_id)?,
                device_id_arg(device_id)?,
                role.into(),
            )?;
            println!("{}", serde_json::to_string_pretty(&updated)?);
        }
        Command::RemoveMember {
            workspace_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime
                .remove_member(workspace_id_arg(workspace_id)?, device_id_arg(device_id)?)?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::RemoveMemberWithOpenMls {
            workspace_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_member_with_openmls(
                workspace_id_arg(workspace_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::RemoveMemberWithKeyRotation {
            workspace_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_member_with_key_rotation(
                workspace_id_arg(workspace_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::AddChannelMember {
            workspace_id,
            channel_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let added = runtime.add_channel_member(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&added)?);
        }
        Command::RemoveChannelMember {
            workspace_id,
            channel_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_channel_member(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::RemoveChannelMemberWithOpenMls {
            workspace_id,
            channel_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_channel_member_with_openmls(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::RemoveChannelMemberWithKeyRotation {
            workspace_id,
            channel_id,
            device_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let removed = runtime.remove_channel_member_with_key_rotation(
                workspace_id_arg(workspace_id)?,
                channel_id_arg(channel_id)?,
                device_id_arg(device_id)?,
            )?;
            println!("{}", serde_json::to_string_pretty(&removed)?);
        }
        Command::Snapshot {
            workspace_id,
            decrypt,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let workspace_id = workspace_id_arg(workspace_id)?;
            let snapshot = if decrypt {
                runtime.decrypted_workspace_snapshot(workspace_id)?
            } else {
                runtime.workspace_snapshot(workspace_id)?
            };
            println!("{}", serde_json::to_string_pretty(&snapshot)?);
        }
        Command::SearchWorkspace {
            workspace_id,
            query,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let results =
                runtime.search_workspace_messages(workspace_id_arg(workspace_id)?, query)?;
            println!("{}", serde_json::to_string_pretty(&results)?);
        }
        Command::ReindexWorkspaceSearch { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let indexed = runtime.reindex_workspace_search(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&indexed)?);
        }
        Command::PublishQueue { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let queue = runtime.workspace_publish_queue(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&queue)?);
        }
        Command::StorageHealth { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let health = runtime.workspace_storage_health(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&health)?);
        }
        Command::RepairStorageMetadata { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let repair =
                runtime.repair_workspace_storage_metadata(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&repair)?);
        }
        Command::PublishWorkspace { workspace_id, peer } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let published =
                publish_workspace_with_transport(&runtime, &transport, &peer, workspace_id).await?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::PublishEventWithTrustSnapshot {
            workspace_id,
            event_id,
            peer,
        } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let event_id = event_id_arg(event_id)?;
            let peer = peer_address(peer)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let published = publish_event_with_trust_snapshot_with_transport(
                &runtime,
                &transport,
                &peer,
                workspace_id,
                event_id,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::BackupWorkspace { workspace_id, peer } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let published =
                backup_workspace_with_transport(&runtime, &transport, &peer, workspace_id).await?;
            println!("{}", serde_json::to_string_pretty(&published)?);
        }
        Command::PullWorkspace { workspace_id, peer } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let pulled =
                pull_workspace_with_transport(&runtime, &transport, &peer, workspace_id).await?;
            println!("{}", serde_json::to_string_pretty(&pulled)?);
        }
        Command::SyncWorkspace { workspace_id, peer } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let synced =
                sync_workspace_with_transport(&runtime, &transport, &peer, workspace_id).await?;
            println!("{}", serde_json::to_string_pretty(&synced)?);
        }
        Command::SubmitJoinRequest {
            peer,
            workspace_id,
            request_file,
        } => {
            let peer = peer_address(peer)?;
            let workspace_id = optional_workspace_id_arg(workspace_id)?;
            let request_file = checked_cli_path_arg(request_file, "join request file")?;
            let request = read_key_transfer_json_file(&request_file)?;
            let transport = cli_peer_transport();
            let result = submit_join_request_with_transport(
                &transport,
                &peer,
                workspace_id.as_ref(),
                request,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::SubmitJoinResponse {
            peer,
            workspace_id,
            response_file,
        } => {
            let peer = peer_address(peer)?;
            let workspace_id = optional_workspace_id_arg(workspace_id)?;
            let response_file = checked_cli_path_arg(response_file, "join response file")?;
            let response = read_key_transfer_json_file(&response_file)?;
            let transport = cli_peer_transport();
            let result = submit_join_response_with_transport(
                &transport,
                &peer,
                workspace_id.as_ref(),
                response,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::FetchJoinRequests {
            workspace_id,
            peer,
            max_entries,
        } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let transport = cli_peer_transport();
            let result =
                fetch_join_requests_with_transport(&transport, &peer, &workspace_id, max_entries)
                    .await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::FetchJoinResponses {
            workspace_id,
            peer,
            max_entries,
        } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peer = peer_address(peer)?;
            let transport = cli_peer_transport();
            let result =
                fetch_join_responses_with_transport(&transport, &peer, &workspace_id, max_entries)
                    .await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::RetryBlobTransfers {
            workspace_id,
            peers,
        } => {
            let workspace_id = workspace_id_arg(workspace_id)?;
            let peers = peer_addresses(peers)?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let transport = cli_peer_transport();
            let retried =
                retry_blob_transfers_with_transport(&runtime, &transport, workspace_id, &peers)
                    .await?;
            println!("{}", serde_json::to_string_pretty(&retried)?);
        }
        Command::RotateWorkspaceManualKeys { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let rotated = runtime.rotate_workspace_manual_keys(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&rotated)?);
        }
        Command::ExportWorkspaceKey { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let exported = runtime.export_workspace_key(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&exported)?);
        }
        Command::ImportWorkspaceKey { key_file } => {
            let key_file = checked_cli_path_arg(key_file, "key transfer JSON file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let key_bytes = read_key_transfer_json_file(&key_file)?;
            let exported = serde_json::from_slice::<WorkspaceKeyExport>(&key_bytes)?;
            let imported = runtime.import_workspace_key(exported)?;
            println!("{}", serde_json::to_string_pretty(&imported)?);
        }
        Command::ExportChannelKey {
            workspace_id,
            channel_id,
        } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let exported = runtime
                .export_channel_key(workspace_id_arg(workspace_id)?, channel_id_arg(channel_id)?)?;
            println!("{}", serde_json::to_string_pretty(&exported)?);
        }
        Command::ImportChannelKey { key_file } => {
            let key_file = checked_cli_path_arg(key_file, "key transfer JSON file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let key_bytes = read_key_transfer_json_file(&key_file)?;
            let exported = serde_json::from_slice::<ChannelKeyExport>(&key_bytes)?;
            let imported = runtime.import_channel_key(exported)?;
            println!("{}", serde_json::to_string_pretty(&imported)?);
        }
        Command::ExportRecoveryBundle {
            workspace_id,
            passphrase,
            passphrase_stdin,
            passphrase_file,
        } => {
            let passphrase_file =
                checked_optional_cli_path_arg(passphrase_file, "recovery passphrase file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            if passphrase.is_some() {
                eprintln!(
                    "warning: --passphrase is deprecated; use the hidden terminal prompt, --passphrase-stdin, or --passphrase-file"
                );
            }
            let mut stdin = std::io::stdin().lock();
            let mut prompter = TerminalPrompter;
            let passphrase = secret_input::resolve_recovery_passphrase(
                passphrase,
                passphrase_stdin,
                passphrase_file.as_deref(),
                true,
                &mut stdin,
                &mut prompter,
            )?;
            let exported = runtime
                .export_workspace_recovery_bundle(workspace_id_arg(workspace_id)?, &passphrase)?;
            println!("{}", serde_json::to_string_pretty(&exported)?);
        }
        Command::ImportRecoveryBundle {
            bundle_file,
            passphrase,
            passphrase_stdin,
            passphrase_file,
        } => {
            let bundle_file = checked_cli_path_arg(bundle_file, "recovery bundle JSON file")?;
            let passphrase_file =
                checked_optional_cli_path_arg(passphrase_file, "recovery passphrase file")?;
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            if passphrase.is_some() {
                eprintln!(
                    "warning: --passphrase is deprecated; use the hidden terminal prompt, --passphrase-stdin, or --passphrase-file"
                );
            }
            let mut stdin = std::io::stdin().lock();
            let mut prompter = TerminalPrompter;
            let passphrase = secret_input::resolve_recovery_passphrase(
                passphrase,
                passphrase_stdin,
                passphrase_file.as_deref(),
                false,
                &mut stdin,
                &mut prompter,
            )?;
            let bundle_bytes = read_recovery_bundle_json_file(&bundle_file)?;
            let bundle = serde_json::from_slice::<WorkspaceRecoveryBundle>(&bundle_bytes)?;
            let imported = runtime.import_workspace_recovery_bundle(bundle, &passphrase)?;
            println!("{}", serde_json::to_string_pretty(&imported)?);
        }
        Command::ExportTrustSnapshot { workspace_id } => {
            let runtime = open_runtime(
                &data_dir,
                identity_file.clone(),
                cli.identity_passphrase.as_deref(),
            )?;
            let snapshot = runtime.export_trust_snapshot(workspace_id_arg(workspace_id)?)?;
            println!("{}", serde_json::to_string_pretty(&snapshot)?);
        }
        Command::SampleEvent => {
            let identity = resolve_identity(
                &data_dir,
                identity_file.as_deref(),
                cli.identity_passphrase.as_deref(),
            )?;
            let signed = signed_sample_events(&identity)?;
            println!("{}", serde_json::to_string_pretty(&signed)?);
        }
        Command::PublishSample { peer } => {
            let peer = peer_address(peer)?;
            let transport = cli_peer_transport();
            let identity = resolve_identity(
                &data_dir,
                identity_file.as_deref(),
                cli.identity_passphrase.as_deref(),
            )?;
            let event_ids = publish_sample_with_transport(&transport, &peer, &identity).await?;
            for event_id in event_ids {
                println!("{event_id}");
            }
        }
        Command::Inventory { peer } => {
            let peer = peer_address(peer)?;
            let transport = cli_peer_transport();
            for event_id in fetch_inventory_with_transport(&transport, &peer).await? {
                println!("{event_id}");
            }
        }
        Command::PeerHello { peer } => {
            let peer = peer_address(peer)?;
            let transport = cli_peer_transport();
            let payload = match transport.peer_hello(&peer).await? {
                Some(capabilities) => serde_json::json!({
                    "supported": true,
                    "capabilities": capabilities,
                }),
                None => serde_json::json!({
                    "supported": false,
                }),
            };
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        Command::UpdateFeed { ref action } => {
            run_update_feed_command(action)?;
        }
        Command::Version => {
            print_version_json()?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests;
