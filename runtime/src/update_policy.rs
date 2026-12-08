use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use chaft_identity::{
    ed25519_verifying_key_from_seed, generate_ed25519_keypair, sign_raw_ed25519,
    verify_raw_ed25519_strict,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

use crate::{
    RuntimeError,
    local_file_io::{read_local_metadata_file_with_limit, sync_secret_parent_directory},
};

mod codec;
use codec::{
    compare_os_versions, decode_base64_64, decode_base64_strict, decode_hex_32, encode_base64,
    encode_hex_lower, format_rfc3339_unix_secs, parse_rfc3339_unix_secs, parse_semver,
    semver_matches_range, update_err, validate_semver_range, validate_trusted_https_url,
};

pub const SIGNED_UPDATE_FEED_ENVELOPE_VERSION: u32 = 2;
pub const SIGNED_UPDATE_FEED_KIND: &str = "chaft.signed-update-feed.v2";
pub const UPDATE_FEED_V2_TYPE: &str = "chaft.update-feed.v2";
pub const UPDATE_FEED_MAX_BYTES: usize = 256 * 1024;
pub const ROOT_DELEGATION_DOMAIN: &[u8] = b"chaft:v2:root-delegation\0";
pub const UPDATE_FEED_DOMAIN: &[u8] = b"chaft:v2:update-feed\0";
const MAX_CLOCK_SKEW_SECS: i64 = 300;
const KEY_FILE_MAX_BYTES: usize = 16 * 1024;

pub fn ed25519_key_id(public_key_bytes: &[u8; 32]) -> String {
    let digest = Sha256::digest(public_key_bytes);
    encode_hex_lower(&digest[..8])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootTrustAnchor {
    pub key_id: String,
    pub public_key_hex: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootTrustStore {
    pub schema_version: u32,
    pub threshold: usize,
    #[serde(default)]
    pub ceremony_pending: bool,
    pub roots: Vec<RootTrustAnchor>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelegatedFeedKey {
    pub key_id: String,
    pub public_key_hex: String,
    pub channels: Vec<String>,
    pub not_before: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootDelegationV2 {
    pub schema_version: u32,
    pub delegation_version: u64,
    pub min_feed_sequence: u64,
    pub not_before: String,
    pub expires_at: String,
    pub feed_signing_keys: Vec<DelegatedFeedKey>,
    #[serde(default)]
    pub revoked_key_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootKeySignature {
    pub root_key_id: String,
    pub signature_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedRootDelegation {
    pub payload_base64: String,
    pub signatures: Vec<RootKeySignature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDeprecationRule {
    pub range: String,
    pub sunset_at: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisory_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRevocationRule {
    pub version: String,
    pub severity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cve: Option<String>,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisory_url: Option<String>,
    #[serde(default)]
    pub block_sync: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateRolloutPolicy {
    pub percentage: u8,
    pub seed: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateLifecyclePolicy {
    #[serde(default)]
    pub minimum_supported_version: Option<String>,
    #[serde(default)]
    pub recommended_version: Option<String>,
    #[serde(default)]
    pub deprecated_ranges: Vec<UpdateDeprecationRule>,
    #[serde(default)]
    pub revoked_versions: Vec<UpdateRevocationRule>,
    #[serde(default)]
    pub rollout: Option<UpdateRolloutPolicy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFeedTargetV2 {
    pub version: String,
    #[serde(default)]
    pub bundle_version: Option<String>,
    pub tag: String,
    #[serde(default)]
    pub published_at: Option<String>,
    pub signing_status: String,
    #[serde(default)]
    pub minimum_os_version: Option<String>,
    pub filename: String,
    pub download_url: String,
    pub release_page_url: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub storage_format_version: u32,
    #[serde(default)]
    pub min_reader_storage_format_version: Option<u32>,
    #[serde(default)]
    pub protocol_version: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFeedV2 {
    pub schema_version: u32,
    pub feed_type: String,
    pub channel: String,
    pub sequence: u64,
    pub published_at: String,
    pub expires_at: String,
    pub storage_format_version: u32,
    pub protocol_version: u32,
    #[serde(default)]
    pub policy: UpdateLifecyclePolicy,
    pub targets: BTreeMap<String, UpdateFeedTargetV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedUpdateFeedEnvelopeV2 {
    pub envelope_version: u32,
    pub kind: String,
    pub payload_base64: String,
    pub key_id: String,
    pub signature_base64: String,
    pub delegation: SignedRootDelegation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePolicyState {
    UpToDate,
    UpdateAvailable,
    Deprecated,
    SunsetRequired,
    SecurityRequired,
    OsUnsupported,
    RolloutDeferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdatePolicySeverity {
    None,
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedUpdateFeed {
    pub delegation_version: u64,
    pub min_feed_sequence: u64,
    pub signing_key_id: String,
    pub feed: UpdateFeedV2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePolicyDecision {
    pub state: UpdatePolicyState,
    pub severity: UpdatePolicySeverity,
    pub update_available: bool,
    pub update_required: bool,
    pub block_sync: bool,
    pub latest_version: Option<String>,
    pub recommended_version: Option<String>,
    pub minimum_supported_version: Option<String>,
    pub reason: Option<String>,
    pub cve: Option<String>,
    pub advisory_url: Option<String>,
    pub sunset_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_os_compatibility_reason: Option<String>,
    pub target_entry: Option<UpdateFeedTargetV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePolicyEvaluationInput {
    pub current_version: String,
    pub target: String,
    #[serde(default)]
    pub current_os_version: Option<String>,
    #[serde(default)]
    pub install_bucket: Option<String>,
    #[serde(default)]
    pub now_unix_secs: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedUpdatePolicyResult {
    pub verified: VerifiedUpdateFeed,
    pub decision: UpdatePolicyDecision,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSigningKeyFile {
    pub schema_version: u32,
    pub key_id: String,
    pub label: String,
    pub public_key_hex: String,
    pub seed_hex: String,
}

impl Drop for UpdateSigningKeyFile {
    fn drop(&mut self) {
        self.seed_hex.zeroize();
    }
}

fn current_unix_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    i64::try_from(secs).unwrap_or(i64::MAX)
}

fn build_domain_message(domain: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut msg = Vec::with_capacity(domain.len() + payload.len());
    msg.extend_from_slice(domain);
    msg.extend_from_slice(payload);
    msg
}

fn verify_trust_store(
    trust_store: &RootTrustStore,
) -> Result<BTreeMap<&str, [u8; 32]>, RuntimeError> {
    if trust_store.ceremony_pending {
        return Err(update_err(
            "root trust store is still marked ceremonyPending",
        ));
    }
    if trust_store.schema_version != 2 {
        return Err(update_err(format!(
            "unsupported root trust store schemaVersion: {}",
            trust_store.schema_version
        )));
    }
    if trust_store.threshold == 0 || trust_store.threshold > trust_store.roots.len() {
        return Err(update_err(format!(
            "invalid root trust threshold {} for {} root(s)",
            trust_store.threshold,
            trust_store.roots.len()
        )));
    }
    let mut roots_by_id = BTreeMap::new();
    for root in &trust_store.roots {
        let pubkey = decode_hex_32(&root.public_key_hex, "root publicKeyHex")?;
        if root.key_id != ed25519_key_id(&pubkey) {
            return Err(update_err(format!(
                "root anchor keyId {} does not match public key digest",
                root.key_id
            )));
        }
        if roots_by_id.insert(root.key_id.as_str(), pubkey).is_some() {
            return Err(update_err(format!(
                "duplicate root anchor keyId {}",
                root.key_id
            )));
        }
    }
    Ok(roots_by_id)
}

fn validate_feed_contents(
    feed: &UpdateFeedV2,
    delegation: &RootDelegationV2,
    expected_channel: &str,
    now_unix_secs: i64,
    min_seen_feed_sequence: u64,
) -> Result<(), RuntimeError> {
    if feed.schema_version != 2 {
        return Err(update_err(format!(
            "unsupported update feed schemaVersion: {}",
            feed.schema_version
        )));
    }
    if feed.feed_type != UPDATE_FEED_V2_TYPE {
        return Err(update_err(format!(
            "unexpected update feedType: {}",
            feed.feed_type
        )));
    }
    if feed.channel != expected_channel {
        return Err(update_err(format!(
            "update feed channel {} does not match expected {}",
            feed.channel, expected_channel
        )));
    }
    if feed.sequence < delegation.min_feed_sequence || feed.sequence < min_seen_feed_sequence {
        return Err(update_err(format!(
            "update feed sequence {} is rolled back (min delegation={}, min seen={})",
            feed.sequence, delegation.min_feed_sequence, min_seen_feed_sequence
        )));
    }
    let published = parse_rfc3339_unix_secs(&feed.published_at, "feed.publishedAt")?;
    let expires = parse_rfc3339_unix_secs(&feed.expires_at, "feed.expiresAt")?;
    if published > expires {
        return Err(update_err("feed.publishedAt exceeds feed.expiresAt"));
    }
    if published > now_unix_secs.saturating_add(MAX_CLOCK_SKEW_SECS) {
        return Err(update_err("update feed publishedAt is in the future"));
    }
    if now_unix_secs > expires {
        return Err(update_err("update feed has expired"));
    }

    if let Some(ref min_ver) = feed.policy.minimum_supported_version {
        parse_semver(min_ver, "policy.minimumSupportedVersion")?;
    }
    if let Some(ref rec_ver) = feed.policy.recommended_version {
        parse_semver(rec_ver, "policy.recommendedVersion")?;
    }
    if let Some(ref rollout) = feed.policy.rollout {
        if rollout.percentage > 100 {
            return Err(update_err("policy.rollout.percentage must be 0..=100"));
        }
        if rollout.seed.trim().is_empty() {
            return Err(update_err("policy.rollout.seed must not be empty"));
        }
    }
    for rule in &feed.policy.deprecated_ranges {
        validate_semver_range(&rule.range, "policy.deprecatedRanges.range")?;
        parse_rfc3339_unix_secs(&rule.sunset_at, "policy.deprecatedRanges.sunsetAt")?;
        if let Some(ref url) = rule.advisory_url {
            validate_trusted_https_url(url, "policy.deprecatedRanges.advisoryUrl")?;
        }
    }
    for rule in &feed.policy.revoked_versions {
        parse_semver(&rule.version, "policy.revokedVersions.version")?;
        if let Some(ref url) = rule.advisory_url {
            validate_trusted_https_url(url, "policy.revokedVersions.advisoryUrl")?;
        }
    }
    for (target_name, entry) in &feed.targets {
        parse_semver(&entry.version, &format!("targets.{target_name}.version"))?;
        if entry.sha256.len() != 64 || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(update_err(format!(
                "targets.{target_name}.sha256 must be 64 hex characters"
            )));
        }
        if entry.size_bytes == 0 {
            return Err(update_err(format!(
                "targets.{target_name}.sizeBytes must be > 0"
            )));
        }
        validate_trusted_https_url(
            &entry.download_url,
            &format!("targets.{target_name}.downloadUrl"),
        )?;
        validate_trusted_https_url(
            &entry.release_page_url,
            &format!("targets.{target_name}.releasePageUrl"),
        )?;
    }
    Ok(())
}

pub fn verify_signed_update_feed(
    envelope_bytes: &[u8],
    trust_store: &RootTrustStore,
    expected_channel: &str,
    now_unix_secs: i64,
    min_seen_delegation_version: u64,
    min_seen_feed_sequence: u64,
) -> Result<VerifiedUpdateFeed, RuntimeError> {
    if envelope_bytes.len() > UPDATE_FEED_MAX_BYTES {
        return Err(update_err(format!(
            "signed update feed size {} exceeds max {UPDATE_FEED_MAX_BYTES}",
            envelope_bytes.len()
        )));
    }
    let roots_by_id = verify_trust_store(trust_store)?;
    let envelope: SignedUpdateFeedEnvelopeV2 = serde_json::from_slice(envelope_bytes)
        .map_err(|err| update_err(format!("invalid signed update feed JSON: {err}")))?;
    if envelope.envelope_version != SIGNED_UPDATE_FEED_ENVELOPE_VERSION {
        return Err(update_err(format!(
            "unsupported envelopeVersion: {}",
            envelope.envelope_version
        )));
    }
    if envelope.kind != SIGNED_UPDATE_FEED_KIND {
        return Err(update_err(format!(
            "unexpected envelope kind: {}",
            envelope.kind
        )));
    }

    let delegation_payload = decode_base64_strict(&envelope.delegation.payload_base64)?;
    let delegation_msg = build_domain_message(ROOT_DELEGATION_DOMAIN, &delegation_payload);
    let mut valid_root_signers = HashSet::new();
    for sig in &envelope.delegation.signatures {
        let Some(root_pubkey) = roots_by_id.get(sig.root_key_id.as_str()) else {
            continue;
        };
        if !valid_root_signers.insert(sig.root_key_id.as_str()) {
            return Err(update_err(format!(
                "duplicate root signature for keyId {}",
                sig.root_key_id
            )));
        }
        let sig_bytes = decode_base64_64(&sig.signature_base64, "delegation root signature")?;
        verify_raw_ed25519_strict(root_pubkey, &delegation_msg, &sig_bytes).map_err(|_| {
            update_err(format!(
                "invalid root delegation signature for keyId {}",
                sig.root_key_id
            ))
        })?;
    }
    if valid_root_signers.len() < trust_store.threshold {
        return Err(update_err(format!(
            "delegation has {} valid root signature(s), below threshold {}",
            valid_root_signers.len(),
            trust_store.threshold
        )));
    }

    let delegation: RootDelegationV2 = serde_json::from_slice(&delegation_payload)
        .map_err(|err| update_err(format!("invalid root delegation payload JSON: {err}")))?;
    if delegation.schema_version != 2 {
        return Err(update_err(format!(
            "unsupported root delegation schemaVersion: {}",
            delegation.schema_version
        )));
    }
    if delegation.delegation_version < min_seen_delegation_version {
        return Err(update_err(format!(
            "delegationVersion {} is below min seen {}",
            delegation.delegation_version, min_seen_delegation_version
        )));
    }
    let del_not_before = parse_rfc3339_unix_secs(&delegation.not_before, "delegation.notBefore")?;
    let del_expires = parse_rfc3339_unix_secs(&delegation.expires_at, "delegation.expiresAt")?;
    if del_not_before > del_expires {
        return Err(update_err(
            "delegation.notBefore exceeds delegation.expiresAt",
        ));
    }
    if del_not_before > now_unix_secs.saturating_add(MAX_CLOCK_SKEW_SECS) {
        return Err(update_err("root delegation is not yet valid"));
    }
    if now_unix_secs > del_expires {
        return Err(update_err("root delegation has expired"));
    }

    if delegation
        .revoked_key_ids
        .iter()
        .any(|id| id == &envelope.key_id)
    {
        return Err(update_err(format!(
            "feed signing key {} has been revoked",
            envelope.key_id
        )));
    }
    let mut matching_key: Option<&DelegatedFeedKey> = None;
    let mut seen_feed_key_ids = HashSet::new();
    for key in &delegation.feed_signing_keys {
        if !seen_feed_key_ids.insert(key.key_id.as_str()) {
            return Err(update_err(format!(
                "duplicate delegated feed signing keyId {}",
                key.key_id
            )));
        }
        if key.key_id == envelope.key_id {
            matching_key = Some(key);
        }
    }
    let signer_key = matching_key.ok_or_else(|| {
        update_err(format!(
            "feed signing key {} is not authorized by root delegation",
            envelope.key_id
        ))
    })?;
    let signer_pubkey = decode_hex_32(&signer_key.public_key_hex, "signer publicKeyHex")?;
    if signer_key.key_id != ed25519_key_id(&signer_pubkey) {
        return Err(update_err(format!(
            "delegated signer keyId {} does not match public key digest",
            signer_key.key_id
        )));
    }
    if !signer_key
        .channels
        .iter()
        .any(|channel| channel == expected_channel)
    {
        return Err(update_err(format!(
            "feed signing key {} is not authorized for channel {expected_channel}",
            signer_key.key_id
        )));
    }
    let key_not_before = parse_rfc3339_unix_secs(&signer_key.not_before, "signer.notBefore")?;
    let key_expires = parse_rfc3339_unix_secs(&signer_key.expires_at, "signer.expiresAt")?;
    if key_not_before > key_expires {
        return Err(update_err("signer.notBefore exceeds signer.expiresAt"));
    }
    if key_not_before > now_unix_secs.saturating_add(MAX_CLOCK_SKEW_SECS) {
        return Err(update_err("feed signing key is not yet valid"));
    }
    if now_unix_secs > key_expires {
        return Err(update_err("feed signing key has expired"));
    }

    let feed_payload = decode_base64_strict(&envelope.payload_base64)?;
    let feed_msg = build_domain_message(UPDATE_FEED_DOMAIN, &feed_payload);
    let feed_sig = decode_base64_64(&envelope.signature_base64, "feed signature")?;
    verify_raw_ed25519_strict(&signer_pubkey, &feed_msg, &feed_sig)
        .map_err(|_| update_err("invalid feed signature"))?;

    let feed: UpdateFeedV2 = serde_json::from_slice(&feed_payload)
        .map_err(|err| update_err(format!("invalid update feed payload JSON: {err}")))?;
    validate_feed_contents(
        &feed,
        &delegation,
        expected_channel,
        now_unix_secs,
        min_seen_feed_sequence,
    )?;

    Ok(VerifiedUpdateFeed {
        delegation_version: delegation.delegation_version,
        min_feed_sequence: delegation.min_feed_sequence,
        signing_key_id: envelope.key_id,
        feed,
    })
}

fn rollout_allows_bucket(rollout: &UpdateRolloutPolicy, bucket: Option<&str>) -> bool {
    if rollout.percentage >= 100 {
        return true;
    }
    if rollout.percentage == 0 {
        return false;
    }
    let bucket = bucket.unwrap_or("default");
    let digest = Sha256::digest(format!("{}:{bucket}", rollout.seed).as_bytes());
    digest[0] % 100 < rollout.percentage
}

pub fn evaluate_update_policy(
    feed: &UpdateFeedV2,
    input: &UpdatePolicyEvaluationInput,
) -> Result<UpdatePolicyDecision, RuntimeError> {
    let current = parse_semver(&input.current_version, "currentVersion")?;
    let now_secs = input.now_unix_secs.unwrap_or_else(current_unix_secs);
    let target_entry = feed.targets.get(&input.target).cloned();
    let latest_version = target_entry.as_ref().map(|entry| entry.version.clone());
    let recommended_version = feed
        .policy
        .recommended_version
        .clone()
        .or_else(|| latest_version.clone());
    let minimum_supported_version = feed.policy.minimum_supported_version.clone();

    let has_newer_target = match target_entry.as_ref() {
        Some(entry) => {
            let target_ver = parse_semver(&entry.version, "target.version")?;
            current < target_ver
        }
        None => false,
    };

    let target_os_compatibility_reason = if has_newer_target {
        target_entry.as_ref().and_then(|entry| {
            let minimum = entry.minimum_os_version.as_deref()?;
            let compatibility = input
                .current_os_version
                .as_deref()
                .and_then(|current| compare_os_versions(current, minimum).ok());
            match compatibility {
                Some(Ordering::Less) => Some(format!(
                    "Chaft {} requires macOS {minimum} or later. Update macOS in System Settings, then check again.",
                    entry.version
                )),
                None if matches!(input.target.as_str(), "macos-arm64" | "macos-x86_64") =>
                    Some(format!(
                        "Chaft {} requires macOS {minimum} or later. Chaft couldn’t verify this Mac’s macOS version.",
                        entry.version
                    )),
                _ => None,
            }
        })
    } else {
        None
    };
    let compatible_update_available = has_newer_target && target_os_compatibility_reason.is_none();

    for rev in &feed.policy.revoked_versions {
        let revoked_ver = parse_semver(&rev.version, "policy.revokedVersions.version")?;
        if current == revoked_ver {
            return Ok(UpdatePolicyDecision {
                state: UpdatePolicyState::SecurityRequired,
                severity: UpdatePolicySeverity::Critical,
                update_available: compatible_update_available,
                update_required: true,
                block_sync: rev.block_sync,
                latest_version,
                recommended_version,
                minimum_supported_version,
                reason: Some(rev.reason.clone()),
                cve: rev.cve.clone(),
                advisory_url: rev.advisory_url.clone(),
                sunset_at: None,
                target_os_compatibility_reason,
                target_entry,
            });
        }
    }

    if let Some(ref min_ver_str) = minimum_supported_version {
        let min_ver = parse_semver(min_ver_str, "policy.minimumSupportedVersion")?;
        if current < min_ver {
            let reason = format!(
                "Version {} is below minimum supported version {min_ver_str}. Please update Chaft.",
                input.current_version
            );
            return Ok(UpdatePolicyDecision {
                state: UpdatePolicyState::SunsetRequired,
                severity: UpdatePolicySeverity::Critical,
                update_available: compatible_update_available,
                update_required: true,
                block_sync: false,
                latest_version,
                recommended_version,
                minimum_supported_version,
                reason: Some(reason),
                cve: None,
                advisory_url: None,
                sunset_at: None,
                target_os_compatibility_reason,
                target_entry,
            });
        }
    }

    for rule in &feed.policy.deprecated_ranges {
        if semver_matches_range(&current, &rule.range, "policy.deprecatedRanges.range")? {
            let sunset_secs =
                parse_rfc3339_unix_secs(&rule.sunset_at, "policy.deprecatedRanges.sunsetAt")?;
            if now_secs >= sunset_secs {
                return Ok(UpdatePolicyDecision {
                    state: UpdatePolicyState::SunsetRequired,
                    severity: UpdatePolicySeverity::Critical,
                    update_available: compatible_update_available,
                    update_required: true,
                    block_sync: false,
                    latest_version,
                    recommended_version,
                    minimum_supported_version,
                    reason: Some(rule.reason.clone()),
                    cve: None,
                    advisory_url: rule.advisory_url.clone(),
                    sunset_at: Some(rule.sunset_at.clone()),
                    target_os_compatibility_reason,
                    target_entry,
                });
            }
            return Ok(UpdatePolicyDecision {
                state: UpdatePolicyState::Deprecated,
                severity: UpdatePolicySeverity::Warning,
                update_available: compatible_update_available,
                update_required: false,
                block_sync: false,
                latest_version,
                recommended_version,
                minimum_supported_version,
                reason: Some(rule.reason.clone()),
                cve: None,
                advisory_url: rule.advisory_url.clone(),
                sunset_at: Some(rule.sunset_at.clone()),
                target_os_compatibility_reason,
                target_entry,
            });
        }
    }

    if has_newer_target && let Some(ref entry) = target_entry {
        if let Some(ref compatibility_reason) = target_os_compatibility_reason {
            return Ok(UpdatePolicyDecision {
                state: UpdatePolicyState::OsUnsupported,
                severity: UpdatePolicySeverity::Warning,
                update_available: false,
                update_required: false,
                block_sync: false,
                latest_version,
                recommended_version,
                minimum_supported_version,
                reason: Some(compatibility_reason.clone()),
                cve: None,
                advisory_url: None,
                sunset_at: None,
                target_os_compatibility_reason,
                target_entry,
            });
        }

        if let Some(ref rollout) = feed.policy.rollout
            && !rollout_allows_bucket(rollout, input.install_bucket.as_deref())
        {
            return Ok(UpdatePolicyDecision {
                state: UpdatePolicyState::RolloutDeferred,
                severity: UpdatePolicySeverity::Info,
                update_available: false,
                update_required: false,
                block_sync: false,
                latest_version,
                recommended_version,
                minimum_supported_version,
                reason: Some(format!(
                    "Chaft {} is rolling out gradually ({}%).",
                    entry.version, rollout.percentage
                )),
                cve: None,
                advisory_url: None,
                sunset_at: None,
                target_os_compatibility_reason,
                target_entry,
            });
        }

        return Ok(UpdatePolicyDecision {
            state: UpdatePolicyState::UpdateAvailable,
            severity: UpdatePolicySeverity::Info,
            update_available: true,
            update_required: false,
            block_sync: false,
            latest_version,
            recommended_version,
            minimum_supported_version,
            reason: None,
            cve: None,
            advisory_url: None,
            sunset_at: None,
            target_os_compatibility_reason,
            target_entry,
        });
    }

    Ok(UpdatePolicyDecision {
        state: UpdatePolicyState::UpToDate,
        severity: UpdatePolicySeverity::None,
        update_available: false,
        update_required: false,
        block_sync: false,
        latest_version,
        recommended_version,
        minimum_supported_version,
        reason: None,
        cve: None,
        advisory_url: None,
        sunset_at: None,
        target_os_compatibility_reason,
        target_entry,
    })
}

pub fn generate_update_signing_key_file(
    path: &Path,
    label: &str,
) -> Result<RootTrustAnchor, RuntimeError> {
    let trimmed_label = label.trim();
    if trimmed_label.is_empty() {
        return Err(update_err("signing key label must not be empty"));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }

    let (seed, public_key) = generate_ed25519_keypair();
    let key_id = ed25519_key_id(&public_key);
    let public_key_hex = encode_hex_lower(&public_key);
    let key_file = UpdateSigningKeyFile {
        schema_version: 2,
        key_id: key_id.clone(),
        label: trimmed_label.to_owned(),
        public_key_hex: public_key_hex.clone(),
        seed_hex: encode_hex_lower(&*seed),
    };
    let encoded = Zeroizing::new(serde_json::to_vec_pretty(&key_file)?);

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path)?;
    file.write_all(&encoded)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        sync_secret_parent_directory(parent)?;
    }

    Ok(RootTrustAnchor {
        key_id,
        public_key_hex,
        label: trimmed_label.to_owned(),
    })
}

fn load_update_signing_key_file(
    path: &Path,
) -> Result<(UpdateSigningKeyFile, Zeroizing<[u8; 32]>), RuntimeError> {
    let bytes = Zeroizing::new(
        read_local_metadata_file_with_limit(path, KEY_FILE_MAX_BYTES, "update signing key file")?
            .ok_or_else(|| update_err(format!("signing key file not found: {}", path.display())))?,
    );
    let key_file: UpdateSigningKeyFile = serde_json::from_slice(&bytes)
        .map_err(|err| update_err(format!("invalid signing key file: {err}")))?;
    if key_file.schema_version != 2 {
        return Err(update_err(format!(
            "unsupported signing key file schemaVersion: {}",
            key_file.schema_version
        )));
    }
    let seed = Zeroizing::new(decode_hex_32(&key_file.seed_hex, "seedHex")?);
    let expected_pub = ed25519_verifying_key_from_seed(&seed);
    let stored_pub = decode_hex_32(&key_file.public_key_hex, "publicKeyHex")?;
    if expected_pub != stored_pub || key_file.key_id != ed25519_key_id(&expected_pub) {
        return Err(update_err("signing key file publicKeyHex/keyId mismatch"));
    }
    Ok((key_file, seed))
}

pub fn sign_root_delegation(
    root_key_paths: &[PathBuf],
    delegation: &RootDelegationV2,
) -> Result<SignedRootDelegation, RuntimeError> {
    if root_key_paths.is_empty() {
        return Err(update_err("at least one root key path is required"));
    }
    if delegation.schema_version != 2 {
        return Err(update_err("RootDelegationV2 schemaVersion must be 2"));
    }
    let payload_bytes = serde_json::to_vec(delegation)?;
    let msg = build_domain_message(ROOT_DELEGATION_DOMAIN, &payload_bytes);
    let mut signatures = Vec::with_capacity(root_key_paths.len());
    let mut seen = HashSet::new();
    for path in root_key_paths {
        let (key_file, seed) = load_update_signing_key_file(path)?;
        if !seen.insert(key_file.key_id.clone()) {
            return Err(update_err(format!(
                "duplicate root key path for keyId {}",
                key_file.key_id
            )));
        }
        let sig = sign_raw_ed25519(&seed, &msg);
        signatures.push(RootKeySignature {
            root_key_id: key_file.key_id.clone(),
            signature_base64: encode_base64(&sig),
        });
    }
    Ok(SignedRootDelegation {
        payload_base64: encode_base64(&payload_bytes),
        signatures,
    })
}

pub fn sign_update_feed(
    signer_key_path: &Path,
    delegation: SignedRootDelegation,
    feed_bytes: &[u8],
) -> Result<SignedUpdateFeedEnvelopeV2, RuntimeError> {
    if feed_bytes.len() > UPDATE_FEED_MAX_BYTES {
        return Err(update_err(format!(
            "update feed payload size {} exceeds max {UPDATE_FEED_MAX_BYTES}",
            feed_bytes.len()
        )));
    }
    let parsed_feed: UpdateFeedV2 = serde_json::from_slice(feed_bytes).map_err(|err| {
        update_err(format!(
            "feed payload is not valid UpdateFeedV2 JSON: {err}"
        ))
    })?;
    if parsed_feed.schema_version != 2 || parsed_feed.feed_type != UPDATE_FEED_V2_TYPE {
        return Err(update_err(
            "feed payload must have schemaVersion 2 and feedType chaft.update-feed.v2",
        ));
    }
    let (key_file, seed) = load_update_signing_key_file(signer_key_path)?;
    let msg = build_domain_message(UPDATE_FEED_DOMAIN, feed_bytes);
    let sig = sign_raw_ed25519(&seed, &msg);
    Ok(SignedUpdateFeedEnvelopeV2 {
        envelope_version: SIGNED_UPDATE_FEED_ENVELOPE_VERSION,
        kind: SIGNED_UPDATE_FEED_KIND.to_owned(),
        payload_base64: encode_base64(feed_bytes),
        key_id: key_file.key_id.clone(),
        signature_base64: encode_base64(&sig),
        delegation,
    })
}

pub fn format_update_timestamp_utc(unix_secs: i64) -> Result<String, RuntimeError> {
    format_rfc3339_unix_secs(unix_secs)
}
