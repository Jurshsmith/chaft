use serde_json::json;

use crate::PORTABLE_EXPORT_KIND;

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
         manifest.json records the selected scope. completeness.json reports known gaps within\n\
         that scope. SHA256SUMS covers every\n\
         archive entry except the checksum file itself.\n\n\
         This is an interoperability copy, not a Chaft backup or recovery kit. It intentionally\n\
         excludes encryption keys, MLS state, device credentials, invite secrets, recovery\n\
         material, peer addresses, raw signed events, and signatures. Keep the archive private:\n\
         it contains unencrypted workspace content.\n\n\
         Format: {PORTABLE_EXPORT_KIND}\n"
    )
}
