#[cfg(unix)]
use std::ffi::OsString;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicU64,
};

use chaft_core::WorkspaceState;
use chaft_crypto::{
    open_attachment_blob, open_message_markdown, sealed_payload_from_encrypted_blob_ref,
};
use chaft_identity::verify_self_contained_event;
use chaft_types::{AttachmentRef, ChannelId, EventBody, MessageId, SignedEvent, WorkspaceId};
use serde::Serialize;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{LocalRuntime, RuntimeError, WorkspaceKey, validate_runtime_path};

mod publish;
mod render;
mod schema;
use publish::*;
use render::*;
use schema::*;

pub const PORTABLE_EXPORT_SCHEMA_VERSION: u32 = 2;
pub const PORTABLE_EXPORT_KIND: &str = "chaft.portable-workspace.v2";
pub(crate) const PORTABLE_EXPORT_SCHEMA_PATH: &str =
    "schemas/chaft-portable-workspace-v2.schema.json";

pub(crate) static PORTABLE_EXPORT_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortableWorkspaceExportOptions {
    pub include_direct_messages: bool,
    pub include_attachments: bool,
}

impl Default for PortableWorkspaceExportOptions {
    fn default() -> Self {
        Self {
            include_direct_messages: true,
            include_attachments: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableWorkspaceExport {
    pub schema_version: u32,
    pub kind: String,
    pub workspace_id: String,
    pub workspace_name: String,
    pub generated_at: String,
    pub output_path: String,
    pub archive_bytes: u64,
    pub archive_sha256: String,
    pub channel_count: usize,
    pub member_count: usize,
    pub message_count: usize,
    pub attachment_count: usize,
    pub included_attachment_count: usize,
    pub missing_attachment_count: usize,
    pub unavailable_message_body_count: usize,
    pub gap_count: usize,
    pub invalid_signature_count: usize,
    pub corrupt_event_count: Option<usize>,
    pub storage_integrity_assessment: String,
    pub warning_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableExportManifest {
    schema_version: u32,
    kind: String,
    generated_at: String,
    generator: PortableGenerator,
    workspace: PortableWorkspaceRecord,
    selection: PortableSelection,
    cutoff: PortableCutoff,
    counts: PortableCounts,
    files: PortableFiles,
    integrity: PortableIntegrity,
    completeness: PortableCompletenessSummary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableGenerator {
    name: String,
    version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableSelection {
    scope: String,
    coverage_scope: String,
    sync_completeness: String,
    readable_channels_only: bool,
    includes_private_channels: bool,
    includes_direct_messages: bool,
    includes_attachments: bool,
    message_state: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableCutoff {
    captured_at: String,
    accepted_event_count: usize,
    parseable_event_count: usize,
    applied_event_count: usize,
    event_inventory_blake3: String,
    causal_frontier_event_ids: Vec<String>,
    source_changed_during_capture: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableCounts {
    channels: usize,
    members: usize,
    messages: usize,
    attachments: usize,
    included_attachments: usize,
    missing_attachments: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableFiles {
    offline_index: String,
    workspace: String,
    channels: String,
    members: String,
    messages: String,
    attachments: String,
    completeness: String,
    schema: String,
    checksums: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableIntegrity {
    algorithm: String,
    checksums_file: String,
    coverage: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableCompletenessSummary {
    status: String,
    warning_count: usize,
    missing_attachment_count: usize,
    unavailable_message_body_count: usize,
    gap_count: usize,
    invalid_signature_count: usize,
    corrupt_event_count: Option<usize>,
    storage_integrity_assessment: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableCompletenessReport {
    schema_version: u32,
    status: String,
    source_changed_during_capture: bool,
    missing_attachments: Vec<PortableMissingAttachment>,
    unavailable_message_bodies: Vec<PortableUnavailableMessageBody>,
    history_gaps: Vec<PortableHistoryGap>,
    invalid_signature_count: usize,
    corrupt_event_count: Option<usize>,
    storage_integrity_assessment: String,
    warnings: Vec<PortableWarning>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableWarning {
    code: String,
    count: usize,
    detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableMissingAttachment {
    attachment_id: String,
    message_id: String,
    display_name: String,
    reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableUnavailableMessageBody {
    message_id: String,
    channel_id: String,
    reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableHistoryGap {
    event_id: String,
    missing_parent_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableWorkspaceRecord {
    schema_version: u32,
    workspace_id: String,
    name: String,
    access_policy: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableChannelRecord {
    schema_version: u32,
    channel_id: String,
    name: String,
    topic: String,
    archived: bool,
    is_private: bool,
    direct_message: bool,
    member_device_ids: Vec<String>,
    direct_message_participant_device_ids: Vec<String>,
    html_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableMemberRecord {
    schema_version: u32,
    actor_id: String,
    actor_kind: String,
    device_id: String,
    person_id: Option<String>,
    display_name: String,
    avatar_id: String,
    role: Option<String>,
    active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableIdentity {
    actor_id: String,
    actor_kind: String,
    device_id: String,
    person_id: Option<String>,
    display_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableReaction {
    value: String,
    count: u32,
    actor_device_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableMessageRecord {
    schema_version: u32,
    message_id: String,
    channel_id: String,
    reply_to_message_id: Option<String>,
    author: PortableIdentity,
    created_event_id: String,
    created_at: String,
    created_at_unix_ms: i64,
    created_at_logical: u32,
    edited_event_id: Option<String>,
    edited_at: Option<String>,
    deleted: bool,
    body_state: String,
    markdown: String,
    attachment_ids: Vec<String>,
    reactions: Vec<PortableReaction>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortableAttachmentRecord {
    schema_version: u32,
    attachment_id: String,
    source_attachment_id: Option<String>,
    message_id: String,
    channel_id: String,
    attachment_index: usize,
    display_name: String,
    media_type: String,
    declared_plaintext_bytes: u64,
    source_blob_hash: String,
    availability: String,
    archive_path: Option<String>,
    plaintext_sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AttachmentPlan {
    record: PortableAttachmentRecord,
    attachment: AttachmentRef,
}

#[derive(Debug)]
pub(crate) struct PortableProjection {
    generated_at: String,
    workspace: PortableWorkspaceRecord,
    channels: Vec<PortableChannelRecord>,
    members: Vec<PortableMemberRecord>,
    messages: Vec<PortableMessageRecord>,
    attachments: Vec<AttachmentPlan>,
    unavailable_message_bodies: Vec<PortableUnavailableMessageBody>,
    history_gaps: Vec<PortableHistoryGap>,
    invalid_signature_count: usize,
    corrupt_event_count: Option<usize>,
    accepted_event_count: usize,
    parseable_event_count: usize,
    applied_event_count: usize,
    event_inventory_blake3: String,
    causal_frontier_event_ids: Vec<String>,
    source_changed_during_capture: bool,
}

pub(crate) struct PortableProjectionContext {
    projection: PortableProjection,
    state: WorkspaceState,
    workspace_key: Option<WorkspaceKey>,
}

pub(crate) enum AttachmentLoad {
    Included(Vec<u8>),
    Missing(&'static str),
}

pub(crate) enum PortableMessageBodyLoad {
    Available(String),
    KeyUnavailable,
    DecryptionFailed,
}

pub(crate) struct PortableAttachmentLink {
    path: String,
    display_name: String,
}

pub(crate) struct PortableExportPublication {
    #[cfg(not(unix))]
    output_path: PathBuf,
    #[cfg(unix)]
    parent_path: PathBuf,
    #[cfg(unix)]
    parent_dir: fs::File,
    #[cfg(unix)]
    parent_device: u64,
    #[cfg(unix)]
    parent_inode: u64,
    #[cfg(unix)]
    temp_name: OsString,
    #[cfg(unix)]
    temp_device: u64,
    #[cfg(unix)]
    temp_inode: u64,
    #[cfg(unix)]
    output_name: OsString,
    #[cfg(not(unix))]
    temp_path: PathBuf,
}

pub(crate) struct ArchiveBuilder {
    zip: ZipWriter<fs::File>,
    checksums: BTreeMap<String, String>,
}

pub(crate) struct CheckedEntryWriter<'a> {
    zip: &'a mut ZipWriter<fs::File>,
    hasher: Sha256,
}

impl Write for CheckedEntryWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.zip.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.zip.flush()
    }
}

impl ArchiveBuilder {
    fn new(file: fs::File) -> Self {
        Self {
            zip: ZipWriter::new(file).set_auto_large_file(),
            checksums: BTreeMap::new(),
        }
    }

    fn write_entry<F>(
        &mut self,
        path: &str,
        compression: CompressionMethod,
        write: F,
    ) -> Result<(), RuntimeError>
    where
        F: FnOnce(&mut CheckedEntryWriter<'_>) -> Result<(), RuntimeError>,
    {
        if path == "SHA256SUMS"
            || self.checksums.contains_key(path)
            || !is_safe_archive_relative_path(path)
        {
            return Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("duplicate, unsafe, or reserved portable export archive path: {path}"),
            )));
        }
        let options = SimpleFileOptions::default()
            .compression_method(compression)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o600);
        self.zip.start_file(path, options)?;
        let checksum = {
            let mut writer = CheckedEntryWriter {
                zip: &mut self.zip,
                hasher: Sha256::new(),
            };
            write(&mut writer)?;
            lower_hex(&writer.hasher.finalize())
        };
        self.checksums.insert(path.to_owned(), checksum);
        Ok(())
    }

    fn write_bytes(
        &mut self,
        path: &str,
        bytes: &[u8],
        compression: CompressionMethod,
    ) -> Result<(), RuntimeError> {
        self.write_entry(path, compression, |writer| {
            writer.write_all(bytes)?;
            Ok(())
        })
    }

    fn write_json<T: Serialize>(&mut self, path: &str, value: &T) -> Result<(), RuntimeError> {
        self.write_entry(path, CompressionMethod::Deflated, |writer| {
            serde_json::to_writer_pretty(&mut *writer, value)?;
            writer.write_all(b"\n")?;
            Ok(())
        })
    }

    fn write_json_lines<T: Serialize>(
        &mut self,
        path: &str,
        values: &[T],
    ) -> Result<(), RuntimeError> {
        self.write_entry(path, CompressionMethod::Deflated, |writer| {
            for value in values {
                serde_json::to_writer(&mut *writer, value)?;
                writer.write_all(b"\n")?;
            }
            Ok(())
        })
    }

    fn finish(mut self) -> Result<fs::File, RuntimeError> {
        let mut checksum_file = String::new();
        for (path, checksum) in &self.checksums {
            checksum_file.push_str(checksum);
            checksum_file.push_str("  ");
            checksum_file.push_str(path);
            checksum_file.push('\n');
        }
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o600);
        self.zip.start_file("SHA256SUMS", options)?;
        self.zip.write_all(checksum_file.as_bytes())?;
        Ok(self.zip.finish()?)
    }
}

impl LocalRuntime {
    /// Creates a portable interoperability archive containing only the current
    /// device's readable workspace projection. It deliberately excludes raw
    /// signed events, encryption keys, MLS state, invites, recovery material,
    /// peer addresses, and device credentials.
    pub fn export_portable_workspace_archive(
        &self,
        workspace_id: WorkspaceId,
        output_path: impl AsRef<Path>,
    ) -> Result<PortableWorkspaceExport, RuntimeError> {
        self.export_portable_workspace_archive_with_options(
            workspace_id,
            output_path,
            PortableWorkspaceExportOptions::default(),
        )
    }

    /// Writes the requested subset of the readable workspace projection.
    pub fn export_portable_workspace_archive_with_options(
        &self,
        workspace_id: WorkspaceId,
        output_path: impl AsRef<Path>,
        options: PortableWorkspaceExportOptions,
    ) -> Result<PortableWorkspaceExport, RuntimeError> {
        let output_path = output_path.as_ref();
        let reported_output_path = output_path.to_path_buf();
        validate_runtime_path(output_path, "portable export output path")?;
        self.validate_portable_export_destination_before_create(output_path)?;
        let parent = output_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let output_path = self.validate_portable_export_destination(output_path, parent)?;

        let mut context = self.portable_export_projection(&workspace_id, options)?;
        let (publication, temp_file) = create_portable_export_temp_file(&output_path)?;
        let export_result = (|| -> Result<PortableWorkspaceExport, RuntimeError> {
            let mut archive = ArchiveBuilder::new(temp_file);
            let mut missing_attachments = Vec::new();
            let mut included_attachment_count = 0_usize;

            for plan in &mut context.projection.attachments {
                if plan.record.availability == "excluded_deleted" {
                    continue;
                }
                match self.load_portable_attachment(
                    &workspace_id,
                    &context.state,
                    context.workspace_key.as_ref(),
                    plan,
                )? {
                    AttachmentLoad::Included(plaintext) => {
                        let path = plan
                            .record
                            .archive_path
                            .as_deref()
                            .expect("attachment plan has archive path");
                        archive.write_bytes(path, &plaintext, CompressionMethod::Stored)?;
                        plan.record.availability = "included".to_owned();
                        plan.record.plaintext_sha256 = Some(sha256_bytes(&plaintext));
                        included_attachment_count += 1;
                    }
                    AttachmentLoad::Missing(reason) => {
                        plan.record.availability = reason.to_owned();
                        plan.record.archive_path = None;
                        missing_attachments.push(PortableMissingAttachment {
                            attachment_id: plan.record.attachment_id.clone(),
                            message_id: plan.record.message_id.clone(),
                            display_name: plan.record.display_name.clone(),
                            reason: reason.to_owned(),
                        });
                    }
                }
            }

            let attachment_records = context
                .projection
                .attachments
                .iter()
                .map(|plan| plan.record.clone())
                .collect::<Vec<_>>();
            validate_portable_export_records(&context.projection, &attachment_records)?;
            let attachment_links = attachment_records
                .iter()
                .filter_map(|record| {
                    record.archive_path.as_ref().map(|path| {
                        (
                            record.attachment_id.clone(),
                            PortableAttachmentLink {
                                path: path.clone(),
                                display_name: record.display_name.clone(),
                            },
                        )
                    })
                })
                .collect::<HashMap<_, _>>();
            let completeness =
                portable_completeness_report(&context.projection, missing_attachments);
            let warning_count = completeness_warning_count(&completeness);

            archive.write_json("data/workspace.json", &context.projection.workspace)?;
            archive.write_json_lines("data/channels.jsonl", &context.projection.channels)?;
            archive.write_json_lines("data/members.jsonl", &context.projection.members)?;
            archive.write_json_lines("data/messages.jsonl", &context.projection.messages)?;
            archive.write_json_lines("data/attachments.jsonl", &attachment_records)?;
            write_offline_html(
                &mut archive,
                &context.projection,
                &attachment_links,
                warning_count > 0,
            )?;
            archive.write_json(PORTABLE_EXPORT_SCHEMA_PATH, &portable_export_json_schema())?;

            archive.write_json("completeness.json", &completeness)?;

            let manifest = PortableExportManifest {
                schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                kind: PORTABLE_EXPORT_KIND.to_owned(),
                generated_at: context.projection.generated_at.clone(),
                generator: PortableGenerator {
                    name: "Chaft".to_owned(),
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                },
                workspace: context.projection.workspace.clone(),
                selection: PortableSelection {
                    scope: "workspace".to_owned(),
                    coverage_scope: "local_device_snapshot".to_owned(),
                    sync_completeness: "not_assessed".to_owned(),
                    readable_channels_only: true,
                    includes_private_channels: true,
                    includes_direct_messages: options.include_direct_messages,
                    includes_attachments: options.include_attachments,
                    message_state: "current".to_owned(),
                },
                cutoff: PortableCutoff {
                    captured_at: context.projection.generated_at.clone(),
                    accepted_event_count: context.projection.accepted_event_count,
                    parseable_event_count: context.projection.parseable_event_count,
                    applied_event_count: context.projection.applied_event_count,
                    event_inventory_blake3: context.projection.event_inventory_blake3.clone(),
                    causal_frontier_event_ids: context.projection.causal_frontier_event_ids.clone(),
                    source_changed_during_capture: context.projection.source_changed_during_capture,
                },
                counts: PortableCounts {
                    channels: context.projection.channels.len(),
                    members: context.projection.members.len(),
                    messages: context.projection.messages.len(),
                    attachments: attachment_records.len(),
                    included_attachments: included_attachment_count,
                    missing_attachments: completeness.missing_attachments.len(),
                },
                files: PortableFiles {
                    offline_index: "index.html".to_owned(),
                    workspace: "data/workspace.json".to_owned(),
                    channels: "data/channels.jsonl".to_owned(),
                    members: "data/members.jsonl".to_owned(),
                    messages: "data/messages.jsonl".to_owned(),
                    attachments: "data/attachments.jsonl".to_owned(),
                    completeness: "completeness.json".to_owned(),
                    schema: PORTABLE_EXPORT_SCHEMA_PATH.to_owned(),
                    checksums: "SHA256SUMS".to_owned(),
                },
                integrity: PortableIntegrity {
                    algorithm: "sha-256".to_owned(),
                    checksums_file: "SHA256SUMS".to_owned(),
                    coverage: "every archive entry except SHA256SUMS".to_owned(),
                },
                completeness: PortableCompletenessSummary {
                    status: completeness.status.clone(),
                    warning_count,
                    missing_attachment_count: completeness.missing_attachments.len(),
                    unavailable_message_body_count: completeness.unavailable_message_bodies.len(),
                    gap_count: completeness.history_gaps.len(),
                    invalid_signature_count: completeness.invalid_signature_count,
                    corrupt_event_count: completeness.corrupt_event_count,
                    storage_integrity_assessment: completeness.storage_integrity_assessment.clone(),
                },
            };
            archive.write_json("manifest.json", &manifest)?;
            archive.write_bytes(
                "README.txt",
                portable_export_readme().as_bytes(),
                CompressionMethod::Deflated,
            )?;

            let mut file = archive.finish()?;
            file.sync_all()?;
            let archive_bytes = file.metadata()?.len();
            let archive_sha256 = hash_open_file(&mut file)?;
            #[cfg(unix)]
            publication.publish(&file)?;
            #[cfg(not(unix))]
            {
                drop(file);
                publication.publish()?;
            }
            let _ = publication.sync_parent();
            Ok(PortableWorkspaceExport {
                schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                kind: PORTABLE_EXPORT_KIND.to_owned(),
                workspace_id: context.projection.workspace.workspace_id.clone(),
                workspace_name: context.projection.workspace.name.clone(),
                generated_at: context.projection.generated_at.clone(),
                output_path: reported_output_path.to_string_lossy().into_owned(),
                archive_bytes,
                archive_sha256,
                channel_count: context.projection.channels.len(),
                member_count: context.projection.members.len(),
                message_count: context.projection.messages.len(),
                attachment_count: attachment_records.len(),
                included_attachment_count,
                missing_attachment_count: completeness.missing_attachments.len(),
                unavailable_message_body_count: completeness.unavailable_message_bodies.len(),
                gap_count: completeness.history_gaps.len(),
                invalid_signature_count: completeness.invalid_signature_count,
                corrupt_event_count: completeness.corrupt_event_count,
                storage_integrity_assessment: completeness.storage_integrity_assessment.clone(),
                warning_count,
            })
        })();

        if export_result.is_err() {
            let _ = publication.cleanup_temp();
        }
        export_result
    }

    fn validate_portable_export_destination(
        &self,
        output_path: &Path,
        parent: &Path,
    ) -> Result<PathBuf, RuntimeError> {
        let file_name = output_path.file_name().ok_or_else(|| {
            RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "portable export path has no file name",
            ))
        })?;
        let canonical_parent = fs::canonicalize(parent)?;
        let resolved_output = canonical_parent.join(file_name);
        let canonical_data_dir = fs::canonicalize(&self.paths.data_dir)?;
        if resolved_output.starts_with(&canonical_data_dir) {
            return Err(RuntimeError::PortableExportDestinationInsideRuntime);
        }

        let identity_parent = self
            .paths
            .identity_file
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if let Ok(canonical_identity_parent) = fs::canonicalize(identity_parent)
            && self
                .paths
                .identity_file
                .file_name()
                .is_some_and(|identity_name| {
                    resolved_output == canonical_identity_parent.join(identity_name)
                })
        {
            return Err(RuntimeError::PortableExportDestinationInsideRuntime);
        }

        match fs::symlink_metadata(&resolved_output) {
            Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_dir() => {
                Err(RuntimeError::PortableExportDestinationUnsafe)
            }
            Ok(_) => Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "portable export destination already exists",
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(resolved_output),
            Err(error) => Err(error.into()),
        }
    }

    fn validate_portable_export_destination_before_create(
        &self,
        output_path: &Path,
    ) -> Result<(), RuntimeError> {
        let destination_exists = match fs::symlink_metadata(output_path) {
            Ok(metadata) if metadata.file_type().is_symlink() || metadata.is_dir() => {
                return Err(RuntimeError::PortableExportDestinationUnsafe);
            }
            Ok(_) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(error.into()),
        };
        let resolved_output = resolve_path_from_existing_ancestor(output_path)?;
        let canonical_data_dir = fs::canonicalize(&self.paths.data_dir)?;
        if resolved_output.starts_with(&canonical_data_dir) {
            return Err(RuntimeError::PortableExportDestinationInsideRuntime);
        }

        let resolved_identity = resolve_path_from_existing_ancestor(&self.paths.identity_file)?;
        if resolved_output == resolved_identity {
            return Err(RuntimeError::PortableExportDestinationInsideRuntime);
        }

        if destination_exists {
            Err(RuntimeError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "portable export destination already exists",
            )))
        } else {
            Ok(())
        }
    }

    fn portable_export_projection(
        &self,
        workspace_id: &WorkspaceId,
        options: PortableWorkspaceExportOptions,
    ) -> Result<PortableProjectionContext, RuntimeError> {
        let (raw_events, source_changed_during_capture) =
            self.stable_portable_export_events(workspace_id)?;
        if raw_events.is_empty() {
            return Err(RuntimeError::WorkspaceHasNoEvents {
                workspace_id: workspace_id.clone(),
            });
        }

        let verified = crate::verified_local_events_for_runtime(&raw_events);
        let mut state = WorkspaceState::new(workspace_id.clone());
        let report = state.apply_batch(&verified)?;
        if !state.members.contains_key(self.identity.device_id()) {
            return Err(chaft_core::AuthorizationError::NotAMember {
                device_id: self.identity.device_id().clone(),
            }
            .into());
        }
        let events_by_id = verified
            .iter()
            .map(|event| (event.event_id.clone(), event.clone()))
            .collect::<HashMap<_, _>>();
        let applied_events = report
            .applied_events
            .iter()
            .filter_map(|event_id| events_by_id.get(event_id).cloned())
            .collect::<Vec<_>>();
        let event_by_id = applied_events
            .iter()
            .map(|event| (event.event_id.clone(), event))
            .collect::<HashMap<_, _>>();

        let selected_channel_ids = state
            .channels
            .iter()
            .filter(|(channel_id, channel)| {
                (options.include_direct_messages || !channel.direct_message)
                    && state.channel_accessible_to(channel_id, self.identity.device_id())
            })
            .map(|(channel_id, _)| channel_id.clone())
            .collect::<HashSet<_>>();
        let visible_raw_events = raw_events
            .iter()
            .filter(|event| portable_event_is_visible(event, &state, &selected_channel_ids))
            .cloned()
            .collect::<Vec<_>>();
        let visible_raw_event_ids = visible_raw_events
            .iter()
            .map(|event| event.event_id.clone())
            .collect::<HashSet<_>>();
        let invalid_signature_count = visible_raw_events
            .iter()
            .filter(|event| {
                !event.author_public_key.is_empty() && verify_self_contained_event(event).is_err()
            })
            .count();
        let accepted_event_count = verified
            .iter()
            .filter(|event| portable_event_is_visible(event, &state, &selected_channel_ids))
            .count();
        let workspace_key = self.load_workspace_key(workspace_id)?;
        let encrypted_body_event_ids = state
            .messages
            .values()
            .filter(|message| {
                selected_channel_ids.contains(&message.channel_id)
                    && !message.deleted
                    && message.sealed_markdown.is_some()
            })
            .map(|message| message.author_event_id.clone())
            .collect::<BTreeSet<_>>();
        let body_loads = self.portable_message_body_loads_for_event_ids(
            workspace_id,
            &state,
            workspace_key.as_ref(),
            &encrypted_body_event_ids,
        )?;
        let (last_known_roles, last_known_person_links) = portable_actor_history(&applied_events);
        let mut actor_device_ids = state.members.keys().cloned().collect::<HashSet<_>>();
        for message in state
            .messages
            .values()
            .filter(|message| selected_channel_ids.contains(&message.channel_id))
        {
            if let Some(created_event) = event_by_id.get(&message.author_event_id) {
                actor_device_ids.insert(created_event.event.author_device_id.clone());
            }
            for reaction in message.reactions.keys() {
                actor_device_ids.extend(message.reaction_author_device_ids(reaction));
            }
        }

        let generated_at = format_datetime(OffsetDateTime::now_utc());
        let workspace = PortableWorkspaceRecord {
            schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
            workspace_id: workspace_id.0.clone(),
            name: state.name.clone().unwrap_or_else(|| "Workspace".to_owned()),
            access_policy: workspace_access_policy_name(state.access_policy).to_owned(),
        };
        let mut channels = selected_channel_ids
            .iter()
            .filter_map(|channel_id| state.channels.get(channel_id))
            .map(|channel| PortableChannelRecord {
                schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                channel_id: channel.channel_id.0.clone(),
                name: channel.name.clone(),
                topic: channel.topic.clone(),
                archived: channel.archived,
                is_private: channel.is_private,
                direct_message: channel.direct_message,
                member_device_ids: sorted_device_ids(&channel.member_device_ids),
                direct_message_participant_device_ids: sorted_device_ids(
                    &channel.direct_message_participant_device_ids,
                ),
                html_path: channel_html_path(&channel.name, &channel.channel_id),
            })
            .collect::<Vec<_>>();
        channels.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.channel_id.cmp(&right.channel_id))
        });

        let mut members = actor_device_ids
            .into_iter()
            .map(|device_id| {
                let identity = portable_identity(&state, &last_known_person_links, &device_id);
                let avatar_id = identity_avatar_id(&state, &last_known_person_links, &device_id);
                let active_member = state.members.get(&device_id);
                let role = active_member
                    .map(|member| member.role)
                    .or_else(|| last_known_roles.get(&device_id).copied())
                    .map(workspace_role_name)
                    .map(str::to_owned);
                PortableMemberRecord {
                    schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                    actor_id: identity.actor_id,
                    actor_kind: identity.actor_kind,
                    device_id: device_id.0,
                    person_id: identity.person_id,
                    display_name: identity.display_name,
                    avatar_id,
                    role,
                    active: active_member.is_some(),
                }
            })
            .collect::<Vec<_>>();
        members.sort_by(|left, right| {
            left.display_name
                .to_lowercase()
                .cmp(&right.display_name.to_lowercase())
                .then_with(|| left.device_id.cmp(&right.device_id))
        });

        let mut latest_edits = HashMap::<MessageId, &SignedEvent>::new();
        for event in &applied_events {
            if let EventBody::MessageEdited { message_id, .. }
            | EventBody::MessageEditedEncrypted { message_id, .. } = &event.event.body
                && state
                    .messages
                    .get(message_id)
                    .is_some_and(|message| selected_channel_ids.contains(&message.channel_id))
            {
                latest_edits.insert(message_id.clone(), event);
            }
        }

        let mut unavailable_message_bodies = Vec::new();
        let mut messages = Vec::new();
        let mut attachments = Vec::new();
        for message in state
            .messages
            .values()
            .filter(|message| selected_channel_ids.contains(&message.channel_id))
        {
            let Some(created_event) = event_by_id.get(&message.author_event_id).copied() else {
                continue;
            };
            let (body_state, markdown) = if message.deleted {
                ("deleted".to_owned(), String::new())
            } else if message.sealed_markdown.is_some() {
                match body_loads.get(&message.author_event_id.0) {
                    Some(PortableMessageBodyLoad::Available(markdown)) => {
                        ("available".to_owned(), markdown.clone())
                    }
                    Some(PortableMessageBodyLoad::DecryptionFailed) => {
                        unavailable_message_bodies.push(PortableUnavailableMessageBody {
                            message_id: message.message_id.0.clone(),
                            channel_id: message.channel_id.0.clone(),
                            reason: "decryption_failed".to_owned(),
                        });
                        ("unavailable_encrypted".to_owned(), String::new())
                    }
                    Some(PortableMessageBodyLoad::KeyUnavailable) | None => {
                        unavailable_message_bodies.push(PortableUnavailableMessageBody {
                            message_id: message.message_id.0.clone(),
                            channel_id: message.channel_id.0.clone(),
                            reason: "decryption_key_unavailable".to_owned(),
                        });
                        ("unavailable_encrypted".to_owned(), String::new())
                    }
                }
            } else {
                ("available".to_owned(), message.markdown.clone())
            };

            let mut attachment_ids = Vec::new();
            let attachment_refs = if options.include_attachments {
                message.attachments.as_slice()
            } else {
                &[]
            };
            for (attachment_index, attachment) in attachment_refs.iter().enumerate() {
                let attachment_id = portable_attachment_id(
                    &message.channel_id,
                    &message.message_id,
                    attachment_index,
                );
                if !message.deleted {
                    attachment_ids.push(attachment_id.clone());
                }
                attachments.push(AttachmentPlan {
                    record: PortableAttachmentRecord {
                        schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                        source_attachment_id: (!attachment.attachment_id.trim().is_empty())
                            .then(|| attachment.attachment_id.clone()),
                        message_id: message.message_id.0.clone(),
                        channel_id: message.channel_id.0.clone(),
                        attachment_index,
                        display_name: attachment.display_name.clone(),
                        media_type: attachment.media_type.clone(),
                        declared_plaintext_bytes: attachment
                            .encryption
                            .as_ref()
                            .map(|encrypted| encrypted.plaintext_byte_len)
                            .unwrap_or(attachment.byte_len),
                        source_blob_hash: attachment.blob_hash.clone(),
                        availability: if message.deleted {
                            "excluded_deleted".to_owned()
                        } else {
                            "pending".to_owned()
                        },
                        archive_path: (!message.deleted).then(|| {
                            attachment_archive_path(
                                &message.channel_id,
                                &message.message_id,
                                attachment_index,
                                attachment,
                            )
                        }),
                        plaintext_sha256: None,
                        attachment_id,
                    },
                    attachment: attachment.clone(),
                });
            }

            let edited_event = latest_edits.get(&message.message_id).copied();
            messages.push(PortableMessageRecord {
                schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
                message_id: message.message_id.0.clone(),
                channel_id: message.channel_id.0.clone(),
                reply_to_message_id: message
                    .reply_to_message_id
                    .as_ref()
                    .map(|message_id| message_id.0.clone()),
                author: portable_identity(
                    &state,
                    &last_known_person_links,
                    &created_event.event.author_device_id,
                ),
                created_event_id: created_event.event_id.0.clone(),
                created_at: format_unix_ms(created_event.event.timestamp.physical_ms),
                created_at_unix_ms: created_event.event.timestamp.physical_ms,
                created_at_logical: created_event.event.timestamp.logical,
                edited_event_id: edited_event.map(|event| event.event_id.0.clone()),
                edited_at: edited_event
                    .map(|event| format_unix_ms(event.event.timestamp.physical_ms)),
                deleted: message.deleted,
                body_state,
                markdown,
                attachment_ids,
                reactions: {
                    let mut reactions = message
                        .reactions
                        .iter()
                        .map(|(value, count)| PortableReaction {
                            value: value.clone(),
                            count: *count,
                            actor_device_ids: message
                                .reaction_author_device_ids(value)
                                .into_iter()
                                .map(|device_id| device_id.0)
                                .collect(),
                        })
                        .collect::<Vec<_>>();
                    reactions.sort_by(|left, right| left.value.cmp(&right.value));
                    reactions
                },
            });
        }
        messages.sort_by(|left, right| {
            left.created_at_unix_ms
                .cmp(&right.created_at_unix_ms)
                .then_with(|| left.created_at_logical.cmp(&right.created_at_logical))
                .then_with(|| left.created_event_id.cmp(&right.created_event_id))
        });
        attachments.sort_by(|left, right| {
            left.record
                .channel_id
                .cmp(&right.record.channel_id)
                .then_with(|| left.record.message_id.cmp(&right.record.message_id))
                .then_with(|| {
                    left.record
                        .attachment_index
                        .cmp(&right.record.attachment_index)
                })
        });

        let history_gaps = report
            .gaps
            .into_iter()
            .filter(|gap| {
                events_by_id.get(&gap.event_id).is_some_and(|event| {
                    portable_event_is_visible(event, &state, &selected_channel_ids)
                })
            })
            .map(|gap| PortableHistoryGap {
                event_id: gap.event_id.0,
                missing_parent_ids: gap
                    .missing_parent_ids
                    .into_iter()
                    .filter(|event_id| visible_raw_event_ids.contains(event_id))
                    .map(|event_id| event_id.0)
                    .collect(),
            })
            .collect::<Vec<_>>();
        let visible_applied_events = applied_events
            .iter()
            .filter(|event| portable_event_is_visible(event, &state, &selected_channel_ids))
            .cloned()
            .collect::<Vec<_>>();
        let causal_frontier_event_ids = causal_frontier(&visible_applied_events);
        let event_inventory_blake3 = event_inventory_fingerprint(&visible_raw_events)?;

        Ok(PortableProjectionContext {
            projection: PortableProjection {
                generated_at,
                workspace,
                channels,
                members,
                messages,
                attachments,
                unavailable_message_bodies,
                history_gaps,
                invalid_signature_count,
                // Corrupt storage rows cannot be safely attributed to a readable
                // channel. Reporting the workspace-global count would disclose
                // activity in channels this device cannot read.
                corrupt_event_count: None,
                accepted_event_count,
                parseable_event_count: visible_raw_events.len(),
                applied_event_count: visible_applied_events.len(),
                event_inventory_blake3,
                causal_frontier_event_ids,
                source_changed_during_capture,
            },
            state,
            workspace_key,
        })
    }

    fn stable_portable_export_events(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Result<(Vec<SignedEvent>, bool), RuntimeError> {
        let mut latest_events = self
            .store
            .list_parseable_events_for_workspace(&workspace_id.0)?;
        let mut latest_fingerprint = authorized_event_inventory_fingerprint(
            &latest_events,
            workspace_id,
            self.identity.device_id(),
        )?;
        for _ in 0..2 {
            let events = self
                .store
                .list_parseable_events_for_workspace(&workspace_id.0)?;
            let fingerprint = authorized_event_inventory_fingerprint(
                &events,
                workspace_id,
                self.identity.device_id(),
            )?;
            if latest_fingerprint == fingerprint {
                return Ok((events, false));
            }
            latest_events = events;
            latest_fingerprint = fingerprint;
        }
        Ok((latest_events, true))
    }

    fn portable_message_body_loads_for_event_ids(
        &self,
        workspace_id: &WorkspaceId,
        state: &WorkspaceState,
        workspace_key: Option<&WorkspaceKey>,
        event_ids: &BTreeSet<chaft_types::EventId>,
    ) -> Result<HashMap<String, PortableMessageBodyLoad>, RuntimeError> {
        let mut body_loads = HashMap::new();
        let mut resolved_content_keys = HashMap::new();
        for message in state.messages.values() {
            if !event_ids.contains(&message.author_event_id)
                || !state.channel_accessible_to(&message.channel_id, self.identity.device_id())
            {
                continue;
            }
            let Some(sealed_markdown) = message.sealed_markdown.as_ref() else {
                continue;
            };
            let cache_key = (message.channel_id.0.clone(), sealed_markdown.key_id.clone());
            if !resolved_content_keys.contains_key(&cache_key) {
                let content_key = self.content_key_for_materialized_payload(
                    workspace_id,
                    &message.channel_id,
                    state,
                    workspace_key,
                    &sealed_markdown.key_id,
                )?;
                resolved_content_keys.insert(cache_key.clone(), content_key);
            }
            let body_load = match resolved_content_keys
                .get(&cache_key)
                .and_then(Option::as_ref)
            {
                Some(content_key) => match open_message_markdown(
                    content_key.content_key(),
                    sealed_markdown,
                    workspace_id,
                    &message.channel_id,
                    &message.message_id,
                ) {
                    Ok(markdown) => PortableMessageBodyLoad::Available(markdown),
                    Err(_) => PortableMessageBodyLoad::DecryptionFailed,
                },
                None => PortableMessageBodyLoad::KeyUnavailable,
            };
            body_loads.insert(message.author_event_id.0.clone(), body_load);
        }
        Ok(body_loads)
    }

    fn load_portable_attachment(
        &self,
        workspace_id: &WorkspaceId,
        state: &WorkspaceState,
        workspace_key: Option<&WorkspaceKey>,
        plan: &AttachmentPlan,
    ) -> Result<AttachmentLoad, RuntimeError> {
        let Some(encrypted) = plan.attachment.encryption.as_ref() else {
            return Ok(AttachmentLoad::Missing("unsupported_encryption_metadata"));
        };
        let ciphertext = match self
            .open_blob_store()?
            .get_complete_bytes(&plan.attachment.blob_hash)
        {
            Ok(Some(ciphertext)) => ciphertext,
            Ok(None) => return Ok(AttachmentLoad::Missing("missing_local_blob")),
            Err(_) => return Ok(AttachmentLoad::Missing("invalid_local_blob")),
        };
        let sealed = sealed_payload_from_encrypted_blob_ref(encrypted, ciphertext);
        let Some(content_key) = self.content_key_for_materialized_payload(
            workspace_id,
            &ChannelId(plan.record.channel_id.clone()),
            state,
            workspace_key,
            &sealed.key_id,
        )?
        else {
            return Ok(AttachmentLoad::Missing("decryption_key_unavailable"));
        };
        match open_attachment_blob(
            content_key.content_key(),
            &sealed,
            workspace_id,
            &ChannelId(plan.record.channel_id.clone()),
            &MessageId(plan.record.message_id.clone()),
            plan.record.attachment_index as u32,
        ) {
            Ok(plaintext) => Ok(AttachmentLoad::Included(plaintext)),
            Err(_) => Ok(AttachmentLoad::Missing("decryption_failed")),
        }
    }
}

#[cfg(test)]
mod tests;
