use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Result, bail};
use chaft_runtime::{
    DelegatedFeedKey, RootDelegationV2, RootTrustStore, SignedRootDelegation,
    UPDATE_FEED_MAX_BYTES, ed25519_key_id, format_update_timestamp_utc,
    generate_update_signing_key_file, sign_root_delegation, sign_update_feed,
    verify_signed_update_feed,
};

use crate::cli_args::UpdateFeedCommand;

fn now_unix_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    i64::try_from(secs).unwrap_or(i64::MAX)
}

fn decode_pubkey_hex(raw: &str) -> Result<([u8; 32], String)> {
    let trimmed = raw.trim();
    if trimmed.len() != 64 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("--signer-pub must be 64 hex characters");
    }
    let mut out = [0u8; 32];
    for (idx, chunk) in trimmed.as_bytes().chunks_exact(2).enumerate() {
        let hex_pair = std::str::from_utf8(chunk)?;
        out[idx] = u8::from_str_radix(hex_pair, 16)?;
    }
    let canonical = trimmed.to_ascii_lowercase();
    Ok((out, canonical))
}

fn write_json_output(path: &Path, mut bytes: Vec<u8>) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    bytes.push(b'\n');
    fs::write(path, bytes)?;
    Ok(())
}

pub(crate) fn run_update_feed_command(command: &UpdateFeedCommand) -> Result<()> {
    match command {
        UpdateFeedCommand::InitKey { out, label } => {
            let anchor = generate_update_signing_key_file(out, label)?;
            println!("{}", serde_json::to_string_pretty(&anchor)?);
            Ok(())
        }
        UpdateFeedCommand::Delegate {
            root_keys,
            delegation_version,
            min_feed_sequence,
            signer_pubs,
            channels,
            valid_days,
            revoked_key_ids,
            not_before_unix_secs,
            out,
        } => {
            if *valid_days == 0 {
                bail!("--valid-days must be >= 1");
            }
            let parsed_channels: Vec<String> = channels
                .split(',')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_owned)
                .collect();
            if parsed_channels.is_empty() {
                bail!("--channels must include at least one channel");
            }
            let start = not_before_unix_secs.unwrap_or_else(now_unix_secs);
            let expires = start
                .checked_add(i64::from(*valid_days) * 86_400)
                .ok_or_else(|| anyhow::anyhow!("delegation validity timestamp overflow"))?;
            let not_before_str = format_update_timestamp_utc(start)?;
            let expires_at_str = format_update_timestamp_utc(expires)?;

            let mut feed_signing_keys = Vec::with_capacity(signer_pubs.len());
            for signer_hex in signer_pubs {
                let (pub_bytes, canonical_hex) = decode_pubkey_hex(signer_hex)?;
                feed_signing_keys.push(DelegatedFeedKey {
                    key_id: ed25519_key_id(&pub_bytes),
                    public_key_hex: canonical_hex,
                    channels: parsed_channels.clone(),
                    not_before: not_before_str.clone(),
                    expires_at: expires_at_str.clone(),
                });
            }

            let delegation = RootDelegationV2 {
                schema_version: 2,
                delegation_version: *delegation_version,
                min_feed_sequence: *min_feed_sequence,
                not_before: not_before_str,
                expires_at: expires_at_str,
                feed_signing_keys,
                revoked_key_ids: revoked_key_ids.clone(),
            };
            let signed = sign_root_delegation(root_keys, &delegation)?;
            let pretty = serde_json::to_string_pretty(&signed)?;
            write_json_output(out, pretty.as_bytes().to_vec())?;
            println!("{pretty}");
            Ok(())
        }
        UpdateFeedCommand::Sign {
            signer_key,
            delegation,
            feed,
            out,
        } => {
            let delegation_bytes = fs::read(delegation)?;
            let delegation_doc: SignedRootDelegation = serde_json::from_slice(&delegation_bytes)?;
            let feed_bytes = fs::read(feed)?;
            if feed_bytes.len() > UPDATE_FEED_MAX_BYTES {
                bail!(
                    "feed file {} exceeds {UPDATE_FEED_MAX_BYTES} bytes",
                    feed.display()
                );
            }
            let envelope = sign_update_feed(signer_key, delegation_doc, &feed_bytes)?;
            write_json_output(out, serde_json::to_vec_pretty(&envelope)?)?;
            let summary = serde_json::json!({
                "envelopeVersion": envelope.envelope_version,
                "kind": envelope.kind,
                "keyId": envelope.key_id,
                "out": out,
            });
            println!("{}", serde_json::to_string_pretty(&summary)?);
            Ok(())
        }
        UpdateFeedCommand::Verify {
            trust_store,
            channel,
            feed,
            min_delegation_version,
            min_sequence,
            now_unix_secs: now_override,
        } => {
            let store_bytes = fs::read(trust_store)?;
            let store: RootTrustStore = serde_json::from_slice(&store_bytes)?;
            let envelope_bytes = fs::read(feed)?;
            let now = now_override.unwrap_or_else(now_unix_secs);
            let verified = verify_signed_update_feed(
                &envelope_bytes,
                &store,
                channel,
                now,
                *min_delegation_version,
                *min_sequence,
            )?;
            println!("{}", serde_json::to_string_pretty(&verified)?);
            Ok(())
        }
    }
}
