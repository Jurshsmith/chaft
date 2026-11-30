#![allow(unused_imports, dead_code, clippy::unwrap_used, clippy::panic)]
use std::fs;

use super::reconcile::*;
use super::*;

#[test]
fn ordered_event_inventory_fingerprint_detects_same_count_replacement_and_reorder() {
    let original = vec![EventId("evt_a".to_owned()), EventId("evt_b".to_owned())];
    let replaced = vec![EventId("evt_a".to_owned()), EventId("evt_c".to_owned())];
    let reordered = vec![EventId("evt_b".to_owned()), EventId("evt_a".to_owned())];

    assert_ne!(
        event_inventory_fingerprint(&original),
        event_inventory_fingerprint(&replaced)
    );
    assert_ne!(
        event_inventory_fingerprint(&original),
        event_inventory_fingerprint(&reordered)
    );
}

#[test]
fn checkpoint_toctou_predicate_accepts_only_reported_local_appends() {
    let start = vec![EventId("evt_a".to_owned()), EventId("evt_b".to_owned())];
    let generated = vec![EventId("evt_generated".to_owned())];
    let expected_end = vec![
        EventId("evt_a".to_owned()),
        EventId("evt_b".to_owned()),
        EventId("evt_generated".to_owned()),
    ];
    assert!(openmls_reconcile_end_inventory_is_expected(
        &start,
        &expected_end,
        &generated
    ));

    let concurrent_append = vec![
        EventId("evt_a".to_owned()),
        EventId("evt_b".to_owned()),
        EventId("evt_concurrent".to_owned()),
        EventId("evt_generated".to_owned()),
    ];
    assert!(!openmls_reconcile_end_inventory_is_expected(
        &start,
        &concurrent_append,
        &generated
    ));

    let replaced_during_reconcile = vec![
        EventId("evt_a".to_owned()),
        EventId("evt_replaced".to_owned()),
        EventId("evt_generated".to_owned()),
    ];
    assert!(!openmls_reconcile_end_inventory_is_expected(
        &start,
        &replaced_during_reconcile,
        &generated
    ));
}

#[test]
fn openmls_secret_fingerprint_detects_corruption_and_deletion() {
    let tempdir = tempfile::tempdir().unwrap();
    let workspace_keys_dir = tempdir.path().join("workspace");
    let package_dir = workspace_keys_dir.join("mls-key-packages");
    let channel_dir = workspace_keys_dir.join("mls-groups").join("channels");
    fs::create_dir_all(&package_dir).unwrap();
    fs::create_dir_all(&channel_dir).unwrap();
    let package_path = package_dir.join("package.json");
    let group_path = channel_dir.join("channel.json");
    fs::write(&package_path, b"package-state").unwrap();
    fs::write(&group_path, b"group-state").unwrap();
    let original = openmls_reconcile_secret_fingerprint(&workspace_keys_dir).unwrap();

    fs::write(&package_path, b"package-corrupt").unwrap();
    let corrupted = openmls_reconcile_secret_fingerprint(&workspace_keys_dir).unwrap();
    assert_ne!(original, corrupted);

    fs::remove_file(&group_path).unwrap();
    let deleted = openmls_reconcile_secret_fingerprint(&workspace_keys_dir).unwrap();
    assert_ne!(corrupted, deleted);
}

#[test]
fn stable_reconcile_records_checkpoint_and_secret_damage_invalidates_it() {
    let tempdir = tempfile::tempdir().unwrap();
    let runtime = LocalRuntime::open(tempdir.path(), None).unwrap();
    let created = runtime
        .create_workspace("OpenMLS checkpoint", "general")
        .unwrap();
    let workspace_id = WorkspaceId(created.workspace_id);

    let first = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(first.published_key_package_event_ids.len(), 4);
    let second = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(second.event_count, 0);
    let stable_snapshot = runtime.openmls_reconcile_snapshot(&workspace_id).unwrap();
    assert!(runtime.openmls_reconcile_checkpoint_matches(&workspace_id, &stable_snapshot));
    let third = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(third, PulledOpenMlsCatchup::default());

    let package_dir = runtime
        .paths
        .workspace_keys_dir
        .join(&workspace_id.0)
        .join("mls-key-packages");
    let mut package_paths = fs::read_dir(&package_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    package_paths.sort();
    fs::write(&package_paths[0], b"corrupt package").unwrap();
    let after_corruption = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(after_corruption.published_key_package_event_ids.len(), 1);

    let settled_again = runtime
        .reconcile_openmls_access(workspace_id.clone())
        .unwrap();
    assert_eq!(settled_again.event_count, 0);
    let stable_again = runtime.openmls_reconcile_snapshot(&workspace_id).unwrap();
    assert!(runtime.openmls_reconcile_checkpoint_matches(&workspace_id, &stable_again));

    package_paths = fs::read_dir(&package_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| fs::read(path).unwrap() != b"corrupt package")
        .collect();
    package_paths.sort();
    fs::remove_file(&package_paths[0]).unwrap();
    let after_deletion = runtime.reconcile_openmls_access(workspace_id).unwrap();
    assert_eq!(after_deletion.published_key_package_event_ids.len(), 1);
}
