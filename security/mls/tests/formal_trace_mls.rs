#![cfg(feature = "formal-trace")]

use std::{fs, path::PathBuf};

use chaft_mls::{
    ExpectedMlsCommitOperation, ForkCommitCandidate, add_member_to_workspace_group,
    apply_group_commit_with_policy, bind_commit_event_id, create_workspace_group, formal_trace,
    generate_device_key_package, join_workspace_group_from_welcome, remove_member_from_group,
    resolve_concurrent_commits, update_own_leaf_in_group,
};

fn trace_output_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("CHAFT_FORMAL_TRACE_OUT_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/formal-traces")
}

#[test]
fn formal_trace_openmls_emits_valid_green_trace() -> Result<(), Box<dyn std::error::Error>> {
    let trace_path = trace_output_dir().join("openmls.jsonl");
    formal_trace::set_output_path(&trace_path)?;

    // 1. Creator ("alice") initializes workspace group at epoch 1.
    let alice_g1 = create_workspace_group("alice", "wrk_trace")?;
    let bob_kp1 = generate_device_key_package("bob")?;
    let bob_kp2 = generate_device_key_package("bob")?;

    // 2. AddMlsMember("alice", "bob") -> epoch 2.
    let added_bob =
        add_member_to_workspace_group(&alice_g1.private_group_state, &bob_kp1.key_package)?;
    let alice_e2 = bind_commit_event_id(&added_bob.updated_private_group_state, "evt_1")?;
    let bob_joined = join_workspace_group_from_welcome(
        &bob_kp1.private_bundle,
        &added_bob.welcome,
        &added_bob.ratchet_tree,
    )?;
    let bob_e2 = bind_commit_event_id(&bob_joined.private_group_state, "evt_1")?;

    // 3. NonCreatorSelfUpdate("bob") -> epoch 3; Alice applies Bob's epoch 3 commit.
    let bob_upd3 = update_own_leaf_in_group(&bob_e2)?;
    let bob_e3 = bind_commit_event_id(&bob_upd3.updated_private_group_state, "evt_2")?;
    let alice_e3 = apply_group_commit_with_policy(
        &alice_e2,
        &bob_upd3.commit,
        Some("evt_2"),
        ExpectedMlsCommitOperation::SelfUpdate {
            expected_sender: "bob",
        },
    )?;

    // 4. Concurrent commits at epoch 4: Alice self-updates (evt_4_a), Bob self-updates (evt_4_b).
    let alice_upd4 = update_own_leaf_in_group(&alice_e3.updated_private_group_state)?;
    let alice_e4 = bind_commit_event_id(&alice_upd4.updated_private_group_state, "evt_4_a")?;
    let bob_upd4 = update_own_leaf_in_group(&bob_e3)?;
    let bob_e4 = bind_commit_event_id(&bob_upd4.updated_private_group_state, "evt_4_b")?;

    let candidates = [
        ForkCommitCandidate {
            event_id: "evt_4_a",
            epoch: alice_upd4.epoch,
            precedence_rank: (3, 0, 100, 0),
            commit: &alice_upd4.commit,
            expected: ExpectedMlsCommitOperation::SelfUpdate {
                expected_sender: "alice",
            },
        },
        ForkCommitCandidate {
            event_id: "evt_4_b",
            epoch: bob_upd4.epoch,
            precedence_rank: (3, 1, 100, 0),
            commit: &bob_upd4.commit,
            expected: ExpectedMlsCommitOperation::SelfUpdate {
                expected_sender: "bob",
            },
        },
    ];
    let resolved = resolve_concurrent_commits(&bob_e4, &candidates)?;
    assert_eq!(resolved.winner_event_id, "evt_4_a");
    assert!(resolved.rolled_back);

    // 5. SEC-01 mismatched commit (outerAuthor="alice", innerSender="bob", target="eve") rejected.
    let mismatched = apply_group_commit_with_policy(
        &alice_e3.updated_private_group_state,
        &bob_upd4.commit,
        Some("evt_mismatched"),
        ExpectedMlsCommitOperation::AddMember {
            expected_sender: "alice",
            invitee_identity: "eve",
            invitee_key_package_ref: None,
            authorized_committers: None,
        },
    );
    assert!(mismatched.is_err());

    // 6. SEC-02 duplicate leaf add is rejected.
    let dup = add_member_to_workspace_group(&alice_e4, &bob_kp2.key_package);
    assert!(dup.is_err());

    // 7. RemoveMember("alice", "bob") removes Bob cleanly.
    let removed = remove_member_from_group(&alice_e4, "bob")?;
    assert_eq!(removed.member_count, 1);

    formal_trace::flush();
    let contents = fs::read_to_string(&trace_path)?;
    assert_eq!(contents.lines().count(), 8);
    assert!(contents.contains("\"accepted\":true"));
    assert!(contents.contains("\"accepted\":false"));
    Ok(())
}
