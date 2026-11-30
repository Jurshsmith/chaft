use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ffi::OsString,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::Ordering,
};

use chaft_core::WorkspaceState;
use chaft_types::{
    AttachmentRef, ChannelId, DeviceId, EventBody, MessageId, PersonId, SignedEvent, WorkspaceId,
    WorkspaceRole,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use zip::CompressionMethod;

use crate::RuntimeError;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

#[cfg(not(unix))]
use std::fs::OpenOptions;

use super::*;

pub(crate) fn validate_portable_export_records(
    projection: &PortableProjection,
    attachments: &[PortableAttachmentRecord],
) -> Result<(), RuntimeError> {
    let mut channel_ids = BTreeSet::new();
    let mut channel_paths = BTreeSet::new();
    for channel in &projection.channels {
        if !channel_ids.insert(channel.channel_id.as_str()) {
            return Err(portable_export_contract_error("duplicate channel id"));
        }
        if !channel_paths.insert(channel.html_path.as_str()) {
            return Err(portable_export_contract_error(
                "duplicate channel HTML archive path",
            ));
        }
    }

    let mut member_ids = BTreeSet::new();
    for member in &projection.members {
        if !member_ids.insert(member.device_id.as_str()) {
            return Err(portable_export_contract_error("duplicate member device id"));
        }
    }

    let mut messages_by_id = HashMap::new();
    for message in &projection.messages {
        if !channel_ids.contains(message.channel_id.as_str()) {
            return Err(portable_export_contract_error(
                "message references an unexported channel",
            ));
        }
        if messages_by_id
            .insert(message.message_id.as_str(), message)
            .is_some()
        {
            return Err(portable_export_contract_error("duplicate message id"));
        }
        if message.attachment_ids.iter().collect::<BTreeSet<_>>().len()
            != message.attachment_ids.len()
        {
            return Err(portable_export_contract_error(
                "message contains duplicate attachment ids",
            ));
        }
    }

    let mut attachment_ids = BTreeSet::new();
    let mut attachment_paths = BTreeSet::new();
    let mut attachment_ids_by_message = HashMap::<&str, BTreeSet<&str>>::new();
    for attachment in attachments {
        if !attachment_ids.insert(attachment.attachment_id.as_str()) {
            return Err(portable_export_contract_error("duplicate attachment id"));
        }
        let Some(message) = messages_by_id.get(attachment.message_id.as_str()) else {
            return Err(portable_export_contract_error(
                "attachment references an unexported message",
            ));
        };
        if attachment.channel_id != message.channel_id {
            return Err(portable_export_contract_error(
                "attachment channel does not match its message",
            ));
        }
        match attachment.availability.as_str() {
            "included"
                if attachment.archive_path.is_some() && attachment.plaintext_sha256.is_some() =>
            {
                let path = attachment.archive_path.as_deref().expect("checked above");
                if !attachment_paths.insert(path) {
                    return Err(portable_export_contract_error(
                        "duplicate attachment archive path",
                    ));
                }
            }
            "included" => {
                return Err(portable_export_contract_error(
                    "included attachment lacks archive integrity metadata",
                ));
            }
            _ if attachment.archive_path.is_none() && attachment.plaintext_sha256.is_none() => {}
            _ => {
                return Err(portable_export_contract_error(
                    "unavailable attachment retains archive integrity metadata",
                ));
            }
        }
        if attachment.availability != "excluded_deleted" {
            attachment_ids_by_message
                .entry(attachment.message_id.as_str())
                .or_default()
                .insert(attachment.attachment_id.as_str());
        }
    }

    for message in &projection.messages {
        let referenced_ids = message
            .attachment_ids
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        let record_ids = attachment_ids_by_message
            .get(message.message_id.as_str())
            .cloned()
            .unwrap_or_default();
        if referenced_ids != record_ids {
            return Err(portable_export_contract_error(
                "message attachment references do not match attachment records",
            ));
        }
    }
    Ok(())
}

pub(crate) fn portable_export_contract_error(detail: &'static str) -> RuntimeError {
    RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("portable export contract violation: {detail}"),
    ))
}

pub(crate) fn portable_completeness_report(
    projection: &PortableProjection,
    mut missing_attachments: Vec<PortableMissingAttachment>,
) -> PortableCompletenessReport {
    missing_attachments.sort_by(|left, right| {
        left.message_id
            .cmp(&right.message_id)
            .then_with(|| left.attachment_id.cmp(&right.attachment_id))
            .then_with(|| left.reason.cmp(&right.reason))
    });
    let mut unavailable_message_bodies = projection.unavailable_message_bodies.clone();
    unavailable_message_bodies.sort_by(|left, right| {
        left.channel_id
            .cmp(&right.channel_id)
            .then_with(|| left.message_id.cmp(&right.message_id))
            .then_with(|| left.reason.cmp(&right.reason))
    });
    let mut history_gaps = projection.history_gaps.clone();
    for gap in &mut history_gaps {
        gap.missing_parent_ids.sort();
        gap.missing_parent_ids.dedup();
    }
    history_gaps.sort_by(|left, right| left.event_id.cmp(&right.event_id));

    let mut warnings = Vec::new();
    push_warning(
        &mut warnings,
        "missing_attachments",
        missing_attachments.len(),
        "Referenced files that were unavailable or could not be safely decrypted were not included.",
    );
    push_warning(
        &mut warnings,
        "unavailable_message_bodies",
        unavailable_message_bodies.len(),
        "Encrypted message bodies that lacked readable local key material or failed authentication were emitted as metadata-only records.",
    );
    push_warning(
        &mut warnings,
        "history_gaps",
        history_gaps.len(),
        "Events with missing causal history or unavailable authorization context were not materialized.",
    );
    push_warning(
        &mut warnings,
        "invalid_signatures",
        projection.invalid_signature_count,
        "Events with invalid self-contained signatures were excluded.",
    );
    if let Some(corrupt_event_count) = projection.corrupt_event_count {
        push_warning(
            &mut warnings,
            "corrupt_events",
            corrupt_event_count,
            "Unparseable event rows in the readable export scope were excluded.",
        );
    }
    push_warning(
        &mut warnings,
        "source_changed_during_capture",
        usize::from(projection.source_changed_during_capture),
        "The local event inventory changed during both capture attempts; the manifest identifies the exact captured inventory.",
    );
    PortableCompletenessReport {
        schema_version: PORTABLE_EXPORT_SCHEMA_VERSION,
        status: if warnings.is_empty() {
            "complete".to_owned()
        } else {
            "complete_with_warnings".to_owned()
        },
        source_changed_during_capture: projection.source_changed_during_capture,
        missing_attachments,
        unavailable_message_bodies,
        history_gaps,
        invalid_signature_count: projection.invalid_signature_count,
        corrupt_event_count: projection.corrupt_event_count,
        storage_integrity_assessment: "not_assessed_for_privacy".to_owned(),
        warnings,
    }
}

pub(crate) fn push_warning(
    warnings: &mut Vec<PortableWarning>,
    code: &str,
    count: usize,
    detail: &str,
) {
    if count > 0 {
        warnings.push(PortableWarning {
            code: code.to_owned(),
            count,
            detail: detail.to_owned(),
        });
    }
}

pub(crate) fn completeness_warning_count(report: &PortableCompletenessReport) -> usize {
    report.warnings.iter().fold(0_usize, |total, warning| {
        total.saturating_add(warning.count)
    })
}

pub(crate) fn write_offline_html(
    archive: &mut ArchiveBuilder,
    projection: &PortableProjection,
    attachment_links: &HashMap<String, PortableAttachmentLink>,
    has_completeness_warnings: bool,
) -> Result<(), RuntimeError> {
    archive.write_entry("index.html", CompressionMethod::Deflated, |writer| {
        write_html_head(writer, &projection.workspace.name)?;
        write!(
            writer,
            "<main><p class=eyebrow>Portable workspace export</p><h1>{}</h1><p class=lede>Readable offline history captured on {}.</p>",
            html_escape(&projection.workspace.name),
            html_escape(&projection.generated_at)
        )?;
        if has_completeness_warnings {
            write!(
                writer,
                "<aside class=warning>This copy has completeness warnings. See <a href=\"completeness.json\">completeness.json</a>.</aside>"
            )?;
        }
        write!(writer, "<section><h2>Conversations</h2><ul class=channels>")?;
        for channel in &projection.channels {
            let label = if channel.direct_message {
                "Direct message"
            } else if channel.is_private {
                "Private room"
            } else {
                "Room"
            };
            write!(
                writer,
                "<li><a href=\"{}\"><strong>{}</strong><span>{}</span></a></li>",
                html_escape(&channel.html_path),
                html_escape(&channel.name),
                label
            )?;
        }
        write!(
            writer,
            "</ul></section><footer>Structured records are in <code>data/</code>. Integrity metadata is in <code>manifest.json</code> and <code>SHA256SUMS</code>.</footer></main></body></html>"
        )?;
        Ok(())
    })?;

    let mut messages_by_channel = HashMap::<&str, Vec<&PortableMessageRecord>>::new();
    for message in &projection.messages {
        messages_by_channel
            .entry(message.channel_id.as_str())
            .or_default()
            .push(message);
    }

    for channel in &projection.channels {
        archive.write_entry(
            &channel.html_path,
            CompressionMethod::Deflated,
            |writer| {
                write_html_head(writer, &channel.name)?;
                write!(
                    writer,
                    "<main><p><a href=\"../../index.html\">← All conversations</a></p><p class=eyebrow>{}</p><h1>{}</h1>",
                    if channel.direct_message {
                        "Direct message"
                    } else if channel.is_private {
                        "Private room"
                    } else {
                        "Room"
                    },
                    html_escape(&channel.name)
                )?;
                if !channel.topic.is_empty() {
                    write!(writer, "<p class=lede>{}</p>", html_escape(&channel.topic))?;
                }
                write!(writer, "<section class=messages>")?;
                for message in messages_by_channel
                    .get(channel.channel_id.as_str())
                    .into_iter()
                    .flatten()
                {
                    write!(
                        writer,
                        "<article id=\"{}\"><header><strong>{}</strong><time>{}</time></header>",
                        html_escape(&safe_component(&message.message_id, "message", 80)),
                        html_escape(&message.author.display_name),
                        html_escape(&message.created_at)
                    )?;
                    if let Some(parent_id) = message.reply_to_message_id.as_ref() {
                        write!(
                            writer,
                            "<p class=reply>Reply to {}</p>",
                            html_escape(parent_id)
                        )?;
                    }
                    if message.deleted {
                        write!(writer, "<p class=muted>Message deleted</p>")?;
                    } else if message.body_state != "available" {
                        write!(writer, "<p class=muted>Encrypted body unavailable on this device</p>")?;
                    } else {
                        write!(
                            writer,
                            "<div class=body>{}</div>",
                            html_escape(&message.markdown)
                        )?;
                    }
                    if !message.attachment_ids.is_empty() {
                        write!(writer, "<ul class=files>")?;
                        for attachment_id in &message.attachment_ids {
                            if let Some(link) = attachment_links.get(attachment_id) {
                                write!(
                                    writer,
                                    "<li><a download=\"{}\" href=\"../../{}\">{}</a></li>",
                                    html_escape(&link.display_name),
                                    html_escape(&link.path),
                                    html_escape(&link.display_name)
                                )?;
                            } else {
                                write!(writer, "<li class=muted>Attachment unavailable</li>")?;
                            }
                        }
                        write!(writer, "</ul>")?;
                    }
                    if !message.reactions.is_empty() {
                        write!(writer, "<p class=reactions>")?;
                        for reaction in &message.reactions {
                            write!(
                                writer,
                                "<span>{} {}</span>",
                                html_escape(&reaction.value),
                                reaction.count
                            )?;
                        }
                        write!(writer, "</p>")?;
                    }
                    write!(writer, "</article>")?;
                }
                write!(writer, "</section></main></body></html>")?;
                Ok(())
            },
        )?;
    }
    Ok(())
}

pub(crate) fn write_html_head(writer: &mut impl Write, title: &str) -> Result<(), RuntimeError> {
    write!(
        writer,
        "<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'\"><title>{}</title><style>{}</style></head><body>",
        html_escape(title),
        PORTABLE_EXPORT_CSS
    )?;
    Ok(())
}

pub(crate) const PORTABLE_EXPORT_CSS: &str = r#"
:root{color-scheme:light dark;font-family:ui-sans-serif,system-ui,sans-serif;line-height:1.5}body{margin:0;background:#101615;color:#edf5f3}main{max-width:860px;margin:auto;padding:48px 24px 80px}.eyebrow{color:#61d8ca;text-transform:uppercase;letter-spacing:.12em;font-size:.75rem;font-weight:700}h1{font-size:2.25rem;line-height:1.1;margin:.25rem 0}.lede,.muted,footer{color:#aebbb8}.warning{padding:14px 16px;margin:24px 0;background:#3b3015;border:1px solid #a6842b;border-radius:10px}.channels{list-style:none;padding:0;display:grid;gap:10px}.channels a{display:flex;justify-content:space-between;gap:16px;padding:14px 16px;background:#17201f;border:1px solid #2b3936;border-radius:10px;text-decoration:none;color:inherit}.channels span{color:#aebbb8;font-size:.875rem}.messages{display:grid;gap:12px;margin-top:28px}article{padding:16px;background:#17201f;border:1px solid #2b3936;border-radius:12px}article header{display:flex;justify-content:space-between;gap:16px}time,.reply{color:#91a29e;font-size:.8rem}.body{white-space:pre-wrap;overflow-wrap:anywhere;margin-top:10px}.files{margin:.75rem 0 0}.reactions{display:flex;gap:8px;flex-wrap:wrap}.reactions span{padding:2px 8px;background:#22302d;border-radius:999px}a{color:#61d8ca}code{font-family:ui-monospace,monospace}footer{margin-top:48px;font-size:.85rem}@media(prefers-color-scheme:light){body{background:#f6faf9;color:#16201e}.channels a,article{background:#fff;border-color:#d7e2df}.warning{background:#fff8df;border-color:#c7a33f}.lede,.muted,footer,.channels span,time,.reply{color:#596966}}
"#;

pub(crate) fn portable_export_json_schema() -> serde_json::Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://chaft.app/schemas/portable-workspace-v2.schema.json",
        "title": "Chaft portable workspace export v2",
        "description": "Schemas for manifest.json and records in data/*.jsonl. Each JSONL line is one independent JSON object.",
        "$defs": {
            "workspace": {
                "type": "object",
                "required": ["schemaVersion", "workspaceId", "name", "accessPolicy"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "workspaceId": {"type": "string", "minLength": 1},
                    "name": {"type": "string"},
                    "accessPolicy": {"enum": ["invite_only", "request_access", "discoverable"]}
                },
                "additionalProperties": true
            },
            "channel": {
                "type": "object",
                "required": ["schemaVersion", "channelId", "name", "topic", "archived", "isPrivate", "directMessage", "memberDeviceIds", "directMessageParticipantDeviceIds", "htmlPath"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "channelId": {"type": "string", "minLength": 1},
                    "name": {"type": "string"},
                    "topic": {"type": "string"},
                    "archived": {"type": "boolean"},
                    "isPrivate": {"type": "boolean"},
                    "directMessage": {"type": "boolean"},
                    "memberDeviceIds": {"type": "array", "items": {"type": "string"}, "uniqueItems": true},
                    "directMessageParticipantDeviceIds": {"type": "array", "items": {"type": "string"}, "uniqueItems": true},
                    "htmlPath": {"type": "string", "minLength": 1}
                },
                "additionalProperties": true
            },
            "member": {
                "type": "object",
                "required": ["schemaVersion", "actorId", "actorKind", "deviceId", "personId", "displayName", "avatarId", "role", "active"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "actorId": {"type": "string", "minLength": 1},
                    "actorKind": {"enum": ["person", "device"]},
                    "deviceId": {"type": "string", "minLength": 1},
                    "personId": {"type": ["string", "null"]},
                    "displayName": {"type": "string"},
                    "avatarId": {"type": "string"},
                    "role": {"type": ["string", "null"], "enum": ["owner", "admin", "member", "guest", null]},
                    "active": {"type": "boolean"}
                },
                "additionalProperties": true
            },
            "identity": {
                "type": "object",
                "required": ["actorId", "actorKind", "deviceId", "personId", "displayName"],
                "properties": {
                    "actorId": {"type": "string", "minLength": 1},
                    "actorKind": {"enum": ["person", "device"]},
                    "deviceId": {"type": "string", "minLength": 1},
                    "personId": {"type": ["string", "null"]},
                    "displayName": {"type": "string"}
                },
                "additionalProperties": true
            },
            "reaction": {
                "type": "object",
                "required": ["value", "count", "actorDeviceIds"],
                "properties": {
                    "value": {"type": "string"},
                    "count": {"type": "integer", "minimum": 1},
                    "actorDeviceIds": {"type": "array", "items": {"type": "string", "minLength": 1}, "minItems": 1, "uniqueItems": true}
                },
                "additionalProperties": true
            },
            "message": {
                "type": "object",
                "required": ["schemaVersion", "messageId", "channelId", "replyToMessageId", "author", "createdEventId", "createdAt", "createdAtUnixMs", "createdAtLogical", "editedEventId", "editedAt", "deleted", "bodyState", "markdown", "attachmentIds", "reactions"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "messageId": {"type": "string", "minLength": 1},
                    "channelId": {"type": "string", "minLength": 1},
                    "replyToMessageId": {"type": ["string", "null"]},
                    "author": {"$ref": "#/$defs/identity"},
                    "createdEventId": {"type": "string", "minLength": 1},
                    "createdAt": {"type": "string", "format": "date-time"},
                    "createdAtUnixMs": {"type": "integer"},
                    "createdAtLogical": {"type": "integer", "minimum": 0},
                    "editedEventId": {"type": ["string", "null"]},
                    "editedAt": {"type": ["string", "null"], "format": "date-time"},
                    "deleted": {"type": "boolean"},
                    "bodyState": {"enum": ["available", "unavailable_encrypted", "deleted"]},
                    "markdown": {"type": "string"},
                    "attachmentIds": {"type": "array", "items": {"type": "string"}, "uniqueItems": true},
                    "reactions": {"type": "array", "items": {"$ref": "#/$defs/reaction"}}
                },
                "allOf": [
                    {
                        "if": {"properties": {"deleted": {"const": true}}, "required": ["deleted"]},
                        "then": {"properties": {"bodyState": {"const": "deleted"}, "markdown": {"const": ""}}}
                    },
                    {
                        "if": {"properties": {"bodyState": {"enum": ["unavailable_encrypted", "deleted"]}}, "required": ["bodyState"]},
                        "then": {"properties": {"markdown": {"const": ""}}}
                    }
                ],
                "additionalProperties": true
            },
            "attachment": {
                "type": "object",
                "required": ["schemaVersion", "attachmentId", "sourceAttachmentId", "messageId", "channelId", "attachmentIndex", "displayName", "mediaType", "declaredPlaintextBytes", "sourceBlobHash", "availability", "archivePath", "plaintextSha256"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "attachmentId": {"type": "string", "minLength": 1},
                    "sourceAttachmentId": {"type": ["string", "null"]},
                    "messageId": {"type": "string", "minLength": 1},
                    "channelId": {"type": "string", "minLength": 1},
                    "attachmentIndex": {"type": "integer", "minimum": 0},
                    "displayName": {"type": "string"},
                    "mediaType": {"type": "string"},
                    "declaredPlaintextBytes": {"type": "integer", "minimum": 0},
                    "sourceBlobHash": {"type": "string"},
                    "availability": {"enum": ["included", "excluded_deleted", "missing_local_blob", "invalid_local_blob", "decryption_key_unavailable", "decryption_failed", "unsupported_encryption_metadata"]},
                    "archivePath": {"type": ["string", "null"]},
                    "plaintextSha256": {"type": ["string", "null"], "pattern": "^[0-9a-f]{64}$"}
                },
                "allOf": [
                    {
                        "if": {"properties": {"availability": {"const": "included"}}, "required": ["availability"]},
                        "then": {"properties": {"archivePath": {"type": "string", "minLength": 1}, "plaintextSha256": {"type": "string", "pattern": "^[0-9a-f]{64}$"}}}
                    },
                    {
                        "if": {"properties": {"availability": {"not": {"const": "included"}}}, "required": ["availability"]},
                        "then": {"properties": {"archivePath": {"type": "null"}, "plaintextSha256": {"type": "null"}}}
                    }
                ],
                "additionalProperties": true
            },
            "missingAttachment": {
                "type": "object",
                "required": ["attachmentId", "messageId", "displayName", "reason"],
                "properties": {
                    "attachmentId": {"type": "string", "minLength": 1},
                    "messageId": {"type": "string", "minLength": 1},
                    "displayName": {"type": "string"},
                    "reason": {"type": "string", "minLength": 1}
                },
                "additionalProperties": true
            },
            "unavailableMessageBody": {
                "type": "object",
                "required": ["messageId", "channelId", "reason"],
                "properties": {
                    "messageId": {"type": "string", "minLength": 1},
                    "channelId": {"type": "string", "minLength": 1},
                    "reason": {"enum": ["decryption_key_unavailable", "decryption_failed"]}
                },
                "additionalProperties": true
            },
            "historyGap": {
                "type": "object",
                "required": ["eventId", "missingParentIds"],
                "properties": {
                    "eventId": {"type": "string", "minLength": 1},
                    "missingParentIds": {"type": "array", "items": {"type": "string"}, "uniqueItems": true}
                },
                "additionalProperties": true
            },
            "warning": {
                "type": "object",
                "required": ["code", "count", "detail"],
                "properties": {
                    "code": {"type": "string", "minLength": 1},
                    "count": {"type": "integer", "minimum": 1},
                    "detail": {"type": "string", "minLength": 1}
                },
                "additionalProperties": true
            },
            "completeness": {
                "type": "object",
                "required": ["schemaVersion", "status", "sourceChangedDuringCapture", "missingAttachments", "unavailableMessageBodies", "historyGaps", "invalidSignatureCount", "corruptEventCount", "storageIntegrityAssessment", "warnings"],
                "properties": {
                    "schemaVersion": {"const": 2},
                    "status": {"enum": ["complete", "complete_with_warnings"]},
                    "sourceChangedDuringCapture": {"type": "boolean"},
                    "missingAttachments": {"type": "array", "items": {"$ref": "#/$defs/missingAttachment"}},
                    "unavailableMessageBodies": {"type": "array", "items": {"$ref": "#/$defs/unavailableMessageBody"}},
                    "historyGaps": {"type": "array", "items": {"$ref": "#/$defs/historyGap"}},
                    "invalidSignatureCount": {"type": "integer", "minimum": 0},
                    "corruptEventCount": {"type": ["integer", "null"], "minimum": 0},
                    "storageIntegrityAssessment": {"const": "not_assessed_for_privacy"},
                    "warnings": {"type": "array", "items": {"$ref": "#/$defs/warning"}}
                },
                "additionalProperties": true
            }
        },
        "type": "object",
        "required": ["schemaVersion", "kind", "generatedAt", "generator", "workspace", "selection", "cutoff", "counts", "files", "integrity", "completeness"],
        "properties": {
            "schemaVersion": {"const": 2},
            "kind": {"const": "chaft.portable-workspace.v2"},
            "generatedAt": {"type": "string", "format": "date-time"},
            "generator": {
                "type": "object",
                "required": ["name", "version"],
                "properties": {"name": {"type": "string"}, "version": {"type": "string"}},
                "additionalProperties": true
            },
            "workspace": {"$ref": "#/$defs/workspace"},
            "selection": {
                "type": "object",
                "required": ["scope", "coverageScope", "syncCompleteness", "readableChannelsOnly", "includesPrivateChannels", "includesDirectMessages", "includesAttachments", "messageState"],
                "properties": {
                    "scope": {"const": "workspace"},
                    "coverageScope": {"const": "local_device_snapshot"},
                    "syncCompleteness": {"const": "not_assessed"},
                    "readableChannelsOnly": {"const": true},
                    "includesPrivateChannels": {"type": "boolean"},
                    "includesDirectMessages": {"type": "boolean"},
                    "includesAttachments": {"type": "boolean"},
                    "messageState": {"const": "current"}
                },
                "additionalProperties": true
            },
            "cutoff": {
                "type": "object",
                "required": ["capturedAt", "acceptedEventCount", "parseableEventCount", "appliedEventCount", "eventInventoryBlake3", "causalFrontierEventIds", "sourceChangedDuringCapture"],
                "properties": {
                    "capturedAt": {"type": "string", "format": "date-time"},
                    "acceptedEventCount": {"type": "integer", "minimum": 0},
                    "parseableEventCount": {"type": "integer", "minimum": 0},
                    "appliedEventCount": {"type": "integer", "minimum": 0},
                    "eventInventoryBlake3": {"type": "string", "pattern": "^[0-9a-f]{64}$"},
                    "causalFrontierEventIds": {"type": "array", "items": {"type": "string"}, "uniqueItems": true},
                    "sourceChangedDuringCapture": {"type": "boolean"}
                },
                "additionalProperties": true
            },
            "counts": {
                "type": "object",
                "required": ["channels", "members", "messages", "attachments", "includedAttachments", "missingAttachments"],
                "additionalProperties": {"type": "integer", "minimum": 0}
            },
            "files": {
                "type": "object",
                "required": ["offlineIndex", "workspace", "channels", "members", "messages", "attachments", "completeness", "schema", "checksums"],
                "additionalProperties": {"type": "string", "minLength": 1}
            },
            "integrity": {
                "type": "object",
                "required": ["algorithm", "checksumsFile", "coverage"],
                "properties": {
                    "algorithm": {"const": "sha-256"},
                    "checksumsFile": {"const": "SHA256SUMS"},
                    "coverage": {"type": "string"}
                },
                "additionalProperties": true
            },
            "completeness": {
                "type": "object",
                "required": ["status", "warningCount", "missingAttachmentCount", "unavailableMessageBodyCount", "gapCount", "invalidSignatureCount", "corruptEventCount", "storageIntegrityAssessment"],
                "properties": {
                    "status": {"enum": ["complete", "complete_with_warnings"]},
                    "warningCount": {"type": "integer", "minimum": 0},
                    "missingAttachmentCount": {"type": "integer", "minimum": 0},
                    "unavailableMessageBodyCount": {"type": "integer", "minimum": 0},
                    "gapCount": {"type": "integer", "minimum": 0},
                    "invalidSignatureCount": {"type": "integer", "minimum": 0},
                    "corruptEventCount": {"type": ["integer", "null"], "minimum": 0},
                    "storageIntegrityAssessment": {"const": "not_assessed_for_privacy"}
                },
                "additionalProperties": true
            }
        },
        "additionalProperties": true
    })
}

pub(crate) fn portable_export_readme() -> String {
    format!(
        "Chaft portable workspace export\n\n\
         Open index.html for readable offline history. Structured records are in data/.\n\
         Each .jsonl file contains one JSON object per line. The schema is in schemas/.\n\
         completeness.json lists anything that could not be included. SHA256SUMS covers every\n\
         archive entry except the checksum file itself.\n\n\
         This is an interoperability copy, not a Chaft backup or recovery kit. It intentionally\n\
         excludes encryption keys, MLS state, device credentials, invite secrets, recovery\n\
         material, peer addresses, raw signed events, and signatures. Keep the archive private:\n\
         it contains readable workspace content and decrypted file attachments.\n\n\
         Format: {PORTABLE_EXPORT_KIND}\n"
    )
}

pub(crate) fn portable_actor_history(
    events: &[SignedEvent],
) -> (
    HashMap<DeviceId, WorkspaceRole>,
    HashMap<DeviceId, PersonId>,
) {
    let mut roles = HashMap::new();
    let mut person_links = HashMap::new();
    for event in events {
        match &event.event.body {
            EventBody::WorkspaceCreated { .. } => {
                roles.insert(event.event.author_device_id.clone(), WorkspaceRole::Owner);
            }
            EventBody::MemberInvited {
                invitee_device_id,
                role,
            } => {
                roles.insert(invitee_device_id.clone(), *role);
            }
            EventBody::MemberRoleUpdated {
                member_device_id,
                role,
            } => {
                roles.insert(member_device_id.clone(), *role);
            }
            EventBody::PersonDeviceLinked {
                person_id,
                device_id,
            } => {
                person_links.insert(device_id.clone(), person_id.clone());
            }
            _ => {}
        }
    }
    (roles, person_links)
}

pub(crate) fn portable_identity(
    state: &WorkspaceState,
    historical_person_links: &HashMap<DeviceId, PersonId>,
    device_id: &DeviceId,
) -> PortableIdentity {
    let person_id = state
        .person_device_links
        .get(device_id)
        .map(|link| link.person_id.clone())
        .or_else(|| historical_person_links.get(device_id).cloned());
    let person_name = person_id
        .as_ref()
        .and_then(|person_id| state.person_profiles.get(person_id))
        .map(|profile| profile.display_name.as_str())
        .filter(|name| !name.trim().is_empty());
    let device_name = state
        .profiles
        .get(device_id)
        .map(|profile| profile.display_name.as_str())
        .filter(|name| !name.trim().is_empty());
    let (actor_id, actor_kind) = person_id
        .as_ref()
        .map(|person_id| (person_id.0.clone(), "person".to_owned()))
        .unwrap_or_else(|| (device_id.0.clone(), "device".to_owned()));
    PortableIdentity {
        actor_id,
        actor_kind,
        device_id: device_id.0.clone(),
        person_id: person_id.map(|person_id| person_id.0),
        display_name: person_name
            .or(device_name)
            .map(str::to_owned)
            .unwrap_or_else(|| fallback_device_name(device_id)),
    }
}

pub(crate) fn identity_avatar_id(
    state: &WorkspaceState,
    historical_person_links: &HashMap<DeviceId, PersonId>,
    device_id: &DeviceId,
) -> String {
    state
        .person_device_links
        .get(device_id)
        .map(|link| link.person_id.clone())
        .or_else(|| historical_person_links.get(device_id).cloned())
        .and_then(|person_id| state.person_profiles.get(&person_id))
        .map(|profile| profile.avatar_id.trim())
        .filter(|avatar_id| !avatar_id.is_empty())
        .or_else(|| {
            state
                .profiles
                .get(device_id)
                .map(|profile| profile.avatar_id.trim())
                .filter(|avatar_id| !avatar_id.is_empty())
        })
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn fallback_device_name(device_id: &DeviceId) -> String {
    let prefix = device_id.0.chars().take(10).collect::<String>();
    if prefix.is_empty() {
        "Unknown member".to_owned()
    } else {
        format!("Device {prefix}")
    }
}

pub(crate) fn sorted_device_ids(device_ids: &[DeviceId]) -> Vec<String> {
    let mut values = device_ids
        .iter()
        .map(|device_id| device_id.0.clone())
        .collect::<Vec<_>>();
    values.sort();
    values
}

pub(crate) fn workspace_role_name(role: WorkspaceRole) -> &'static str {
    match role {
        WorkspaceRole::Owner => "owner",
        WorkspaceRole::Admin => "admin",
        WorkspaceRole::Member => "member",
        WorkspaceRole::Guest => "guest",
    }
}

pub(crate) fn workspace_access_policy_name(
    policy: chaft_types::WorkspaceAccessPolicy,
) -> &'static str {
    match policy {
        chaft_types::WorkspaceAccessPolicy::InviteOnly => "invite_only",
        chaft_types::WorkspaceAccessPolicy::RequestAccess => "request_access",
        chaft_types::WorkspaceAccessPolicy::Discoverable => "discoverable",
    }
}

pub(crate) fn portable_event_is_visible(
    event: &SignedEvent,
    state: &WorkspaceState,
    readable_channel_ids: &HashSet<ChannelId>,
) -> bool {
    match portable_event_scope(event, state) {
        PortableEventScope::Workspace => true,
        PortableEventScope::Channel(channel_id) => readable_channel_ids.contains(&channel_id),
        PortableEventScope::UnresolvedChannel => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PortableEventScope {
    Workspace,
    Channel(ChannelId),
    UnresolvedChannel,
}

pub(crate) fn portable_event_scope(
    event: &SignedEvent,
    state: &WorkspaceState,
) -> PortableEventScope {
    let body_scope = portable_event_body_scope(&event.event.body, state);
    match (event.event.channel_id.as_ref(), body_scope) {
        (None, PortableEventScope::Workspace) => PortableEventScope::Workspace,
        (None, PortableEventScope::Channel(channel_id))
            if !portable_event_requires_channel_envelope(&event.event.body) =>
        {
            PortableEventScope::Channel(channel_id)
        }
        (Some(envelope_channel_id), PortableEventScope::Channel(body_channel_id))
            if envelope_channel_id == &body_channel_id =>
        {
            PortableEventScope::Channel(body_channel_id)
        }
        // The envelope is not an independent authority boundary. A mismatched
        // or unexpected channel context is fail-closed so a rejected event
        // cannot make unreadable activity affect export diagnostics.
        (Some(_), _) => PortableEventScope::UnresolvedChannel,
        (None, _) => PortableEventScope::UnresolvedChannel,
    }
}

pub(crate) fn portable_event_requires_channel_envelope(body: &EventBody) -> bool {
    matches!(
        body,
        EventBody::OpenMlsChannelGroupMemberAdded { .. }
            | EventBody::OpenMlsChannelGroupMemberRemoved { .. }
            | EventBody::OpenMlsChannelGroupSelfUpdated { .. }
            | EventBody::ContentKeyEpochPublished {
                scope: chaft_types::ContentKeyScope::Channel { .. },
                ..
            }
            | EventBody::MessageCreated { .. }
            | EventBody::MessageReplyCreated { .. }
            | EventBody::MessageCreatedEncrypted { .. }
            | EventBody::MessageReplyCreatedEncrypted { .. }
            | EventBody::MessageEdited { .. }
            | EventBody::MessageEditedEncrypted { .. }
            | EventBody::MessageDeleted { .. }
            | EventBody::ReactionAdded { .. }
            | EventBody::ReactionRemoved { .. }
            | EventBody::ReadMarkerUpdated { .. }
    )
}

pub(crate) fn portable_event_body_scope(
    body: &EventBody,
    state: &WorkspaceState,
) -> PortableEventScope {
    match body {
        EventBody::ChannelCreated { channel_id, .. }
        | EventBody::DirectMessageChannelCreated { channel_id, .. }
        | EventBody::ChannelDetailsUpdated { channel_id, .. }
        | EventBody::ChannelMemberAdded { channel_id, .. }
        | EventBody::ChannelMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberAdded { channel_id, .. }
        | EventBody::OpenMlsChannelGroupMemberRemoved { channel_id, .. }
        | EventBody::OpenMlsChannelGroupSelfUpdated { channel_id, .. }
        | EventBody::ReadMarkerUpdated { channel_id, .. } => {
            PortableEventScope::Channel(channel_id.clone())
        }
        EventBody::ContentKeyEpochPublished {
            scope: chaft_types::ContentKeyScope::Channel { channel_id },
            ..
        } => PortableEventScope::Channel(channel_id.clone()),
        EventBody::ContentKeyEpochPublished {
            scope: chaft_types::ContentKeyScope::Workspace,
            ..
        } => PortableEventScope::Workspace,
        EventBody::MessageCreated { message_id, .. }
        | EventBody::MessageReplyCreated { message_id, .. }
        | EventBody::MessageCreatedEncrypted { message_id, .. }
        | EventBody::MessageReplyCreatedEncrypted { message_id, .. }
        | EventBody::MessageEdited { message_id, .. }
        | EventBody::MessageEditedEncrypted { message_id, .. }
        | EventBody::MessageDeleted { message_id }
        | EventBody::ReactionAdded { message_id, .. }
        | EventBody::ReactionRemoved { message_id, .. } => state
            .messages
            .get(message_id)
            .map(|message| PortableEventScope::Channel(message.channel_id.clone()))
            .unwrap_or(PortableEventScope::UnresolvedChannel),
        EventBody::WorkspaceCreated { .. }
        | EventBody::MemberInvited { .. }
        | EventBody::MemberRoleUpdated { .. }
        | EventBody::WorkspaceAccessPolicyUpdated { .. }
        | EventBody::WorkspaceInviteRecorded { .. }
        | EventBody::WorkspaceInviteCapabilityCreated { .. }
        | EventBody::WorkspaceInviteClaimed { .. }
        | EventBody::WorkspaceInviteResolved { .. }
        | EventBody::WorkspaceJoinRequestRecorded { .. }
        | EventBody::WorkspaceJoinRequestResolved { .. }
        | EventBody::MemberRemoved { .. }
        | EventBody::DeviceProfileUpdated { .. }
        | EventBody::PersonDeviceLinked { .. }
        | EventBody::PersonProfileUpdated { .. }
        | EventBody::DeviceKeyPackagePublished { .. }
        | EventBody::PeerEndpointPublished { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberAdded { .. }
        | EventBody::OpenMlsWorkspaceGroupMemberRemoved { .. }
        | EventBody::OpenMlsWorkspaceGroupSelfUpdated { .. } => PortableEventScope::Workspace,
    }
}

pub(crate) fn authorized_event_inventory_fingerprint(
    events: &[SignedEvent],
    workspace_id: &WorkspaceId,
    device_id: &DeviceId,
) -> Result<String, RuntimeError> {
    let verified = crate::verified_local_events_for_runtime(events);
    let mut state = WorkspaceState::new(workspace_id.clone());
    state.apply_batch(&verified)?;
    let readable_channel_ids = state
        .channels
        .keys()
        .filter(|channel_id| state.channel_accessible_to(channel_id, device_id))
        .cloned()
        .collect::<HashSet<_>>();
    let visible_events = events
        .iter()
        .filter(|event| portable_event_is_visible(event, &state, &readable_channel_ids))
        .cloned()
        .collect::<Vec<_>>();
    event_inventory_fingerprint(&visible_events)
}

pub(crate) fn event_inventory_fingerprint(events: &[SignedEvent]) -> Result<String, RuntimeError> {
    let mut hasher = blake3::Hasher::new();
    let mut records = events
        .iter()
        .map(|event| Ok((event.event_id.0.as_str(), serde_json::to_vec(event)?)))
        .collect::<Result<Vec<_>, RuntimeError>>()?;
    records.sort_unstable_by(|left, right| {
        left.0
            .cmp(right.0)
            .then_with(|| left.1.as_slice().cmp(right.1.as_slice()))
    });
    for (event_id, bytes) in records {
        hasher.update(&(event_id.len() as u64).to_le_bytes());
        hasher.update(event_id.as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub(crate) fn causal_frontier(events: &[SignedEvent]) -> Vec<String> {
    let event_ids = events
        .iter()
        .map(|event| event.event_id.clone())
        .collect::<BTreeSet<_>>();
    let parent_ids = events
        .iter()
        .flat_map(|event| event.event.parents.iter())
        .filter(|parent_id| event_ids.contains(*parent_id))
        .cloned()
        .collect::<BTreeSet<_>>();
    event_ids
        .difference(&parent_ids)
        .map(|event_id| event_id.0.clone())
        .collect()
}

pub(crate) fn portable_attachment_id(
    channel_id: &ChannelId,
    message_id: &MessageId,
    attachment_index: usize,
) -> String {
    let mut hasher = blake3::Hasher::new();
    for value in [channel_id.0.as_bytes(), message_id.0.as_bytes()] {
        hasher.update(&(value.len() as u64).to_le_bytes());
        hasher.update(value);
    }
    hasher.update(&(attachment_index as u64).to_le_bytes());
    format!("att_{}", hasher.finalize().to_hex())
}

pub(crate) fn attachment_archive_path(
    channel_id: &ChannelId,
    message_id: &MessageId,
    attachment_index: usize,
    attachment: &AttachmentRef,
) -> String {
    let channel = safe_component(&channel_id.0, "channel", 64);
    let message = safe_component(&message_id.0, "message", 64);
    let display_name = safe_component(&attachment.display_name, "attachment", 96);
    let attachment_id = portable_attachment_id(channel_id, message_id, attachment_index);
    format!(
        "files/{channel}/{message}/{attachment_index:03}-{}-{display_name}",
        &attachment_id[4..28]
    )
}

pub(crate) fn channel_html_path(name: &str, channel_id: &ChannelId) -> String {
    format!(
        "html/channels/{}-{}.html",
        safe_component(name, "conversation", 72),
        short_hash(&channel_id.0)
    )
}

pub(crate) fn safe_component(value: &str, fallback: &str, max_len: usize) -> String {
    let mut result = String::new();
    let mut pending_separator = false;
    for character in value.chars() {
        if result.len() >= max_len {
            break;
        }
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
            if pending_separator && !result.is_empty() && result.len() < max_len {
                result.push('-');
            }
            pending_separator = false;
            result.push(character.to_ascii_lowercase());
        } else {
            pending_separator = true;
        }
    }
    result = result.trim_matches(['.', '-', '_']).to_owned();
    if result.is_empty() {
        fallback.to_owned()
    } else {
        result
    }
}

pub(crate) fn short_hash(value: &str) -> String {
    blake3::hash(value.as_bytes()).to_hex()[..24].to_owned()
}

pub(crate) fn html_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

pub(crate) fn format_unix_ms(unix_ms: i64) -> String {
    let nanos = i128::from(unix_ms).saturating_mul(1_000_000);
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map(format_datetime)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned())
}

pub(crate) fn format_datetime(value: OffsetDateTime) -> String {
    value
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned())
}

pub(crate) fn resolve_path_from_existing_ancestor(path: &Path) -> Result<PathBuf, RuntimeError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }

    let mut existing = normalized.as_path();
    let mut missing_components = Vec::<OsString>::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let name = existing.file_name().ok_or_else(|| {
                    RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "portable export path has no existing ancestor",
                    ))
                })?;
                missing_components.push(name.to_os_string());
                existing = existing.parent().ok_or_else(|| {
                    RuntimeError::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "portable export path has no parent",
                    ))
                })?;
            }
            Err(error) => return Err(error.into()),
        }
    }

    let mut resolved = fs::canonicalize(existing)?;
    for component in missing_components.iter().rev() {
        resolved.push(component);
    }
    Ok(resolved)
}

pub(crate) fn portable_export_temp_name(file_name: &std::ffi::OsStr, counter: u64) -> OsString {
    let mut temp_name = OsString::from(".");
    temp_name.push(file_name);
    temp_name.push(format!(".tmp.{}.{}", process::id(), counter));
    temp_name
}

#[cfg(unix)]
pub(crate) fn create_portable_export_temp_file(
    path: &Path,
) -> Result<(PortableExportPublication, fs::File), RuntimeError> {
    let file_name = path.file_name().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no file name",
        ))
    })?;
    let parent_path = path.parent().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no parent",
        ))
    })?;
    let parent_fd = rustix::fs::open(
        parent_path,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::CLOEXEC
            | rustix::fs::OFlags::NOFOLLOW,
        rustix::fs::Mode::empty(),
    )
    .map_err(std::io::Error::from)?;
    let parent_dir = fs::File::from(parent_fd);
    let parent_metadata = parent_dir.metadata()?;
    let reopened_parent_path = fs::canonicalize(parent_path)?;
    let reopened_parent_metadata = fs::metadata(&reopened_parent_path)?;
    if reopened_parent_path != parent_path
        || reopened_parent_metadata.dev() != parent_metadata.dev()
        || reopened_parent_metadata.ino() != parent_metadata.ino()
    {
        return Err(RuntimeError::PortableExportDestinationUnsafe);
    }
    for _ in 0..32 {
        let counter = PORTABLE_EXPORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_name = portable_export_temp_name(file_name, counter);
        match rustix::fs::openat(
            &parent_dir,
            &temp_name,
            rustix::fs::OFlags::RDWR
                | rustix::fs::OFlags::CREATE
                | rustix::fs::OFlags::EXCL
                | rustix::fs::OFlags::CLOEXEC
                | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        ) {
            Ok(file) => {
                let file = fs::File::from(file);
                let temp_metadata = file.metadata()?;
                return Ok((
                    PortableExportPublication {
                        parent_path: parent_path.to_path_buf(),
                        parent_device: parent_metadata.dev(),
                        parent_inode: parent_metadata.ino(),
                        parent_dir,
                        temp_name,
                        temp_device: temp_metadata.dev(),
                        temp_inode: temp_metadata.ino(),
                        output_name: file_name.to_os_string(),
                    },
                    file,
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(std::io::Error::from(error).into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique portable export temporary file",
    )))
}

#[cfg(not(unix))]
pub(crate) fn create_portable_export_temp_file(
    path: &Path,
) -> Result<(PortableExportPublication, fs::File), RuntimeError> {
    let file_name = path.file_name().ok_or_else(|| {
        RuntimeError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "portable export path has no file name",
        ))
    })?;
    for _ in 0..32 {
        let counter = PORTABLE_EXPORT_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = path.with_file_name(portable_export_temp_name(file_name, counter));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(file) => {
                return Ok((
                    PortableExportPublication {
                        output_path: path.to_path_buf(),
                        temp_path,
                    },
                    file,
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(RuntimeError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create unique portable export temporary file",
    )))
}

impl PortableExportPublication {
    #[cfg(unix)]
    fn ensure_parent_identity(&self) -> Result<(), RuntimeError> {
        let metadata = fs::metadata(&self.parent_path)?;
        if metadata.dev() != self.parent_device || metadata.ino() != self.parent_inode {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn ensure_temp_identity(&self, completed_file: &fs::File) -> Result<(), RuntimeError> {
        let reopened = rustix::fs::openat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        )
        .map_err(std::io::Error::from)?;
        let reopened = fs::File::from(reopened);
        let expected = completed_file.metadata()?;
        let actual = reopened.metadata()?;
        if expected.dev() != self.temp_device
            || expected.ino() != self.temp_inode
            || actual.dev() != self.temp_device
            || actual.ino() != self.temp_inode
            || expected.len() != actual.len()
        {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(super) fn publish(&self, completed_file: &fs::File) -> Result<(), RuntimeError> {
        self.ensure_parent_identity()?;
        self.ensure_temp_identity(completed_file)?;
        #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
        rustix::fs::renameat_with(
            &self.parent_dir,
            &self.temp_name,
            &self.parent_dir,
            &self.output_name,
            rustix::fs::RenameFlags::NOREPLACE,
        )
        .map_err(std::io::Error::from)?;
        #[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
        {
            rustix::fs::linkat(
                &self.parent_dir,
                &self.temp_name,
                &self.parent_dir,
                &self.output_name,
                rustix::fs::AtFlags::empty(),
            )
            .map_err(std::io::Error::from)?;
            rustix::fs::unlinkat(
                &self.parent_dir,
                &self.temp_name,
                rustix::fs::AtFlags::empty(),
            )
            .map_err(std::io::Error::from)?;
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub(super) fn publish(&self) -> Result<(), RuntimeError> {
        tempfile::TempPath::try_from_path(self.temp_path.clone())?
            .persist_noclobber(&self.output_path)
            .map_err(|error| RuntimeError::Io(error.error))?;
        Ok(())
    }

    #[cfg(unix)]
    pub(super) fn cleanup_temp(&self) -> Result<(), RuntimeError> {
        let reopened = match rustix::fs::openat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NOFOLLOW,
            rustix::fs::Mode::empty(),
        ) {
            Ok(file) => fs::File::from(file),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(std::io::Error::from(error).into()),
        };
        let metadata = reopened.metadata()?;
        if metadata.dev() != self.temp_device || metadata.ino() != self.temp_inode {
            return Err(RuntimeError::PortableExportDestinationUnsafe);
        }
        drop(reopened);
        match rustix::fs::unlinkat(
            &self.parent_dir,
            &self.temp_name,
            rustix::fs::AtFlags::empty(),
        ) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(std::io::Error::from(error).into()),
        }
    }

    #[cfg(not(unix))]
    pub(super) fn cleanup_temp(&self) -> Result<(), RuntimeError> {
        match fs::remove_file(&self.temp_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    #[cfg(unix)]
    pub(super) fn sync_parent(&self) -> Result<(), RuntimeError> {
        self.parent_dir.sync_all()?;
        Ok(())
    }

    #[cfg(not(unix))]
    pub(super) fn sync_parent(&self) -> Result<(), RuntimeError> {
        let parent = self.output_path.parent().unwrap_or_else(|| Path::new("."));
        let _ = fs::File::open(parent).and_then(|directory| directory.sync_all());
        Ok(())
    }
}

pub(crate) fn hash_open_file(file: &mut fs::File) -> Result<String, RuntimeError> {
    let original_position = file.stream_position()?;
    file.seek(SeekFrom::Start(0))?;
    let mut buffer = [0_u8; 64 * 1024];
    let mut hasher = Sha256::new();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    file.seek(SeekFrom::Start(original_position))?;
    Ok(lower_hex(&hasher.finalize()))
}

pub(crate) fn sha256_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    lower_hex(&hasher.finalize())
}

pub(crate) fn lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(DIGITS[usize::from(byte >> 4)] as char);
        encoded.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    encoded
}
