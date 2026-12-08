#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;

use chaft_runtime::{
    DelegatedFeedKey, RootDelegationV2, RootTrustStore, RuntimeError, SignedUpdateFeedEnvelopeV2,
    UPDATE_FEED_V2_TYPE, UpdateDeprecationRule, UpdateFeedTargetV2, UpdateFeedV2,
    UpdateLifecyclePolicy, UpdatePolicyEvaluationInput, UpdatePolicySeverity, UpdatePolicyState,
    UpdateRevocationRule, UpdateRolloutPolicy, evaluate_update_policy, format_update_timestamp_utc,
    generate_update_signing_key_file, sign_root_delegation, sign_update_feed,
    verify_signed_update_feed,
};

const NOW: i64 = 1_800_000_000;

fn sample_target(version: &str, download_url: &str) -> UpdateFeedTargetV2 {
    UpdateFeedTargetV2 {
        version: version.to_owned(),
        bundle_version: Some("10200900".to_owned()),
        tag: format!("v{version}"),
        published_at: Some(format_update_timestamp_utc(NOW - 600).unwrap()),
        signing_status: "notarized".to_owned(),
        minimum_os_version: Some("12.0".to_owned()),
        filename: format!("Chaft-{version}-macOS-arm64.dmg"),
        download_url: download_url.to_owned(),
        release_page_url: format!("https://chaft.ai/releases/{version}/"),
        sha256: "a".repeat(64),
        size_bytes: 44_000_000,
        storage_format_version: 2,
        min_reader_storage_format_version: Some(1),
        protocol_version: Some(1),
    }
}

fn sample_feed(policy: UpdateLifecyclePolicy) -> UpdateFeedV2 {
    let mut targets = BTreeMap::new();
    targets.insert(
        "macos-arm64".to_owned(),
        sample_target(
            "0.2.0",
            "https://github.com/Jurshsmith/chaft/releases/download/v0.2.0/Chaft-0.2.0-macOS-arm64.dmg",
        ),
    );
    UpdateFeedV2 {
        schema_version: 2,
        feed_type: UPDATE_FEED_V2_TYPE.to_owned(),
        channel: "stable".to_owned(),
        sequence: 10,
        published_at: format_update_timestamp_utc(NOW - 60).unwrap(),
        expires_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
        storage_format_version: 2,
        protocol_version: 1,
        policy,
        targets,
    }
}

struct SignedFixture {
    dir: tempfile::TempDir,
    trust_store: RootTrustStore,
    envelope: SignedUpdateFeedEnvelopeV2,
    signer_key_path: std::path::PathBuf,
    root_key_paths: Vec<std::path::PathBuf>,
}

fn build_fixture(threshold: usize, total_roots: usize, feed: &UpdateFeedV2) -> SignedFixture {
    let dir = tempfile::tempdir().unwrap();
    let mut roots = Vec::new();
    let mut root_key_paths = Vec::new();
    for i in 0..total_roots {
        let p = dir.path().join(format!("root-{i}.json"));
        roots.push(generate_update_signing_key_file(&p, &format!("Root {i}")).unwrap());
        root_key_paths.push(p);
    }
    let signer_key_path = dir.path().join("feed-signer.json");
    let signer_pub = generate_update_signing_key_file(&signer_key_path, "CI Feed").unwrap();

    let delegation = RootDelegationV2 {
        schema_version: 2,
        delegation_version: 3,
        min_feed_sequence: 5,
        not_before: format_update_timestamp_utc(NOW - 3_600).unwrap(),
        expires_at: format_update_timestamp_utc(NOW + 86_400 * 90).unwrap(),
        feed_signing_keys: vec![DelegatedFeedKey {
            key_id: signer_pub.key_id,
            public_key_hex: signer_pub.public_key_hex,
            channels: vec!["stable".to_owned()],
            not_before: format_update_timestamp_utc(NOW - 3_600).unwrap(),
            expires_at: format_update_timestamp_utc(NOW + 86_400 * 30).unwrap(),
        }],
        revoked_key_ids: Vec::new(),
    };
    let signed_del = sign_root_delegation(&root_key_paths[..threshold], &delegation).unwrap();
    let feed_bytes = serde_json::to_vec(feed).unwrap();
    let envelope = sign_update_feed(&signer_key_path, signed_del, &feed_bytes).unwrap();
    let trust_store = RootTrustStore {
        schema_version: 2,
        threshold,
        ceremony_pending: false,
        roots,
    };
    SignedFixture {
        dir,
        trust_store,
        envelope,
        signer_key_path,
        root_key_paths,
    }
}

#[test]
fn signed_update_feed_verifies_1of1_and_2of3_quorums_and_rejects_forgeries() {
    let feed = sample_feed(UpdateLifecyclePolicy::default());
    let f1 = build_fixture(1, 1, &feed);
    let bytes1 = serde_json::to_vec(&f1.envelope).unwrap();
    let verified1 =
        verify_signed_update_feed(&bytes1, &f1.trust_store, "stable", NOW, 1, 1).unwrap();
    assert_eq!(verified1.delegation_version, 3);
    assert_eq!(verified1.feed.sequence, 10);

    // 2-of-3 quorum
    let f2 = build_fixture(2, 3, &feed);
    let bytes2 = serde_json::to_vec(&f2.envelope).unwrap();
    verify_signed_update_feed(&bytes2, &f2.trust_store, "stable", NOW, 1, 1).unwrap();

    // Ceremony pending is rejected.
    let mut pending_store = f1.trust_store.clone();
    pending_store.ceremony_pending = true;
    assert!(matches!(
        verify_signed_update_feed(&bytes1, &pending_store, "stable", NOW, 1, 1),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("ceremonyPending")
    ));

    // Below threshold (1 sig when threshold = 2) or duplicate root signature is rejected.
    let mut under_quorum = f2.envelope.clone();
    under_quorum.delegation.signatures.truncate(1);
    assert!(matches!(
        verify_signed_update_feed(
            &serde_json::to_vec(&under_quorum).unwrap(),
            &f2.trust_store,
            "stable",
            NOW,
            1,
            1
        ),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("below threshold")
    ));

    let mut dup_sig = f2.envelope.clone();
    dup_sig.delegation.signatures[1] = dup_sig.delegation.signatures[0].clone();
    assert!(matches!(
        verify_signed_update_feed(
            &serde_json::to_vec(&dup_sig).unwrap(),
            &f2.trust_store,
            "stable",
            NOW,
            1,
            1
        ),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("duplicate root signature")
    ));

    // Tampered feed signature
    let mut tampered = f1.envelope.clone();
    tampered.signature_base64 = f2.envelope.signature_base64.clone();
    assert!(matches!(
        verify_signed_update_feed(
            &serde_json::to_vec(&tampered).unwrap(),
            &f1.trust_store,
            "stable",
            NOW,
            1,
            1
        ),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("invalid feed signature")
    ));

    // Wrong channel, expired feed, rollback delegation/sequence
    assert!(verify_signed_update_feed(&bytes1, &f1.trust_store, "canary", NOW, 1, 1).is_err());
    assert!(
        verify_signed_update_feed(&bytes1, &f1.trust_store, "stable", NOW + 86_401, 1, 1).is_err()
    );
    assert!(verify_signed_update_feed(&bytes1, &f1.trust_store, "stable", NOW, 4, 1).is_err());
    assert!(verify_signed_update_feed(&bytes1, &f1.trust_store, "stable", NOW, 1, 11).is_err());

    // Revoked feed signing key rejected cleanly.
    let signer_id = f1.envelope.key_id.clone();
    let signer_pub = std::fs::read_to_string(&f1.signer_key_path).unwrap();
    let signer_val: serde_json::Value = serde_json::from_str(&signer_pub).unwrap();
    let revoked_del = RootDelegationV2 {
        schema_version: 2,
        delegation_version: 4,
        min_feed_sequence: 5,
        not_before: format_update_timestamp_utc(NOW - 60).unwrap(),
        expires_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
        feed_signing_keys: vec![DelegatedFeedKey {
            key_id: signer_id.clone(),
            public_key_hex: signer_val["publicKeyHex"].as_str().unwrap().to_owned(),
            channels: vec!["stable".to_owned()],
            not_before: format_update_timestamp_utc(NOW - 60).unwrap(),
            expires_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
        }],
        revoked_key_ids: vec![signer_id],
    };
    let signed_rev = sign_root_delegation(&f1.root_key_paths, &revoked_del).unwrap();
    let rev_env = sign_update_feed(
        &f1.signer_key_path,
        signed_rev,
        &serde_json::to_vec(&feed).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        verify_signed_update_feed(
            &serde_json::to_vec(&rev_env).unwrap(),
            &f1.trust_store,
            "stable",
            NOW,
            1,
            1
        ),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("revoked")
    ));

    // Untrusted download URL rejected cleanly.
    let mut bad_url_feed = feed;
    bad_url_feed
        .targets
        .get_mut("macos-arm64")
        .unwrap()
        .download_url = "https://evil.example/Chaft.dmg".to_owned();
    let bad_del = sign_root_delegation(
        &f1.root_key_paths,
        &RootDelegationV2 {
            schema_version: 2,
            delegation_version: 5,
            min_feed_sequence: 5,
            not_before: format_update_timestamp_utc(NOW - 60).unwrap(),
            expires_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
            feed_signing_keys: vec![DelegatedFeedKey {
                key_id: f1.envelope.key_id.clone(),
                public_key_hex: signer_val["publicKeyHex"].as_str().unwrap().to_owned(),
                channels: vec!["stable".to_owned()],
                not_before: format_update_timestamp_utc(NOW - 60).unwrap(),
                expires_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
            }],
            revoked_key_ids: Vec::new(),
        },
    )
    .unwrap();
    let bad_env = sign_update_feed(
        &f1.signer_key_path,
        bad_del,
        &serde_json::to_vec(&bad_url_feed).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        verify_signed_update_feed(
            &serde_json::to_vec(&bad_env).unwrap(),
            &f1.trust_store,
            "stable",
            NOW,
            1,
            1
        ),
        Err(RuntimeError::UpdatePolicy(msg)) if msg.contains("not trusted")
    ));
    let _ = f1.dir;
}

#[test]
fn update_policy_evaluator_covers_all_seven_lifecycle_states() {
    let base_feed = sample_feed(UpdateLifecyclePolicy {
        minimum_supported_version: Some("0.1.0".to_owned()),
        recommended_version: Some("0.2.0".to_owned()),
        deprecated_ranges: vec![UpdateDeprecationRule {
            range: ">=0.1.0, <0.1.5".to_owned(),
            sunset_at: format_update_timestamp_utc(NOW + 86_400).unwrap(),
            reason: "0.1.x approaches end of life".to_owned(),
            advisory_url: Some("https://chaft.ai/releases/0.2.0/".to_owned()),
        }],
        revoked_versions: vec![UpdateRevocationRule {
            version: "0.1.2".to_owned(),
            severity: "critical".to_owned(),
            cve: Some("CVE-2026-0001".to_owned()),
            reason: "Critical P2P signature bypass fixed in 0.2.0".to_owned(),
            advisory_url: Some("https://chaft.ai/security/advisory-1".to_owned()),
            block_sync: true,
        }],
        rollout: Some(UpdateRolloutPolicy {
            percentage: 100,
            seed: "v0.2.0".to_owned(),
        }),
    });

    // 1. UpToDate
    let d1 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.2.0".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: Some("b1".to_owned()),
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d1.state, UpdatePolicyState::UpToDate);
    assert_eq!(d1.severity, UpdatePolicySeverity::None);
    assert!(!d1.update_available);

    // 2. UpdateAvailable
    let d2 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.9".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: Some("b1".to_owned()),
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d2.state, UpdatePolicyState::UpdateAvailable);
    assert_eq!(d2.severity, UpdatePolicySeverity::Info);
    assert!(d2.update_available);
    assert!(!d2.update_required);

    // 3. Deprecated (before sunset)
    let d3 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.4".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: None,
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d3.state, UpdatePolicyState::Deprecated);
    assert_eq!(d3.severity, UpdatePolicySeverity::Warning);
    assert!(d3.update_available);
    assert!(!d3.update_required);

    // 4. SunsetRequired (after sunset date, and also via minimumSupportedVersion)
    let d4 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.4".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: None,
            now_unix_secs: Some(NOW + 86_400),
        },
    )
    .unwrap();
    assert_eq!(d4.state, UpdatePolicyState::SunsetRequired);
    assert_eq!(d4.severity, UpdatePolicySeverity::Critical);
    assert!(d4.update_required);

    let d4b = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.0.9".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: None,
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d4b.state, UpdatePolicyState::SunsetRequired);
    assert!(d4b.update_required);

    // 5. SecurityRequired with blockSync
    let d5 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.2".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: None,
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d5.state, UpdatePolicyState::SecurityRequired);
    assert_eq!(d5.severity, UpdatePolicySeverity::Critical);
    assert!(d5.update_required);
    assert!(d5.block_sync);
    assert_eq!(d5.cve.as_deref(), Some("CVE-2026-0001"));

    // 6. OsUnsupported
    let d6 = evaluate_update_policy(
        &base_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.9".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("11.7.10".to_owned()),
            install_bucket: None,
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d6.state, UpdatePolicyState::OsUnsupported);
    assert_eq!(d6.severity, UpdatePolicySeverity::Warning);
    assert!(!d6.update_available);

    // Compatibility disables installation without overriding a lifecycle rule.
    for (version, now, operating_system, expected_state, required, block_sync) in [
        (
            "0.1.2",
            NOW,
            Some("11.7"),
            UpdatePolicyState::SecurityRequired,
            true,
            true,
        ),
        (
            "0.1.2",
            NOW,
            None,
            UpdatePolicyState::SecurityRequired,
            true,
            true,
        ),
        (
            "0.0.9",
            NOW,
            Some("unknown"),
            UpdatePolicyState::SunsetRequired,
            true,
            false,
        ),
        (
            "0.1.1",
            NOW + 86_400,
            Some("11.7"),
            UpdatePolicyState::SunsetRequired,
            true,
            false,
        ),
        (
            "0.1.1",
            NOW,
            Some("11.7"),
            UpdatePolicyState::Deprecated,
            false,
            false,
        ),
        (
            "0.1.9",
            NOW,
            None,
            UpdatePolicyState::OsUnsupported,
            false,
            false,
        ),
    ] {
        let decision = evaluate_update_policy(
            &base_feed,
            &UpdatePolicyEvaluationInput {
                current_version: version.to_owned(),
                target: "macos-arm64".to_owned(),
                current_os_version: operating_system.map(str::to_owned),
                install_bucket: Some("b1".to_owned()),
                now_unix_secs: Some(now),
            },
        )
        .unwrap();
        assert_eq!(decision.state, expected_state);
        assert_eq!(decision.update_required, required);
        assert_eq!(decision.block_sync, block_sync);
        assert!(!decision.update_available);
        assert!(
            decision
                .target_os_compatibility_reason
                .unwrap()
                .contains("macOS 12.0")
        );
    }

    // 7. RolloutDeferred
    let mut staged_feed = base_feed;
    staged_feed.policy.rollout = Some(UpdateRolloutPolicy {
        percentage: 0,
        seed: "v0.2.0".to_owned(),
    });
    let d7 = evaluate_update_policy(
        &staged_feed,
        &UpdatePolicyEvaluationInput {
            current_version: "0.1.9".to_owned(),
            target: "macos-arm64".to_owned(),
            current_os_version: Some("14.5".to_owned()),
            install_bucket: Some("device-1".to_owned()),
            now_unix_secs: Some(NOW),
        },
    )
    .unwrap();
    assert_eq!(d7.state, UpdatePolicyState::RolloutDeferred);
    assert_eq!(d7.severity, UpdatePolicySeverity::Info);
    assert!(!d7.update_available);
}
