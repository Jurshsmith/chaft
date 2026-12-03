use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chaft_core::{
    WorkspaceState, authorize_event_with_history, authorize_event_with_trust_snapshot,
    trust_snapshot_for_event_from_events,
};
use chaft_types::{
    ChannelId, DeviceId, EventBody, EventId, HybridTimestamp, MessageId,
    SIGNABLE_EVENT_SCHEMA_VERSION_V2, SignableEvent, SignedEvent, WorkspaceId,
    WorkspaceInviteResolution, WorkspaceRole,
};
use proptest::prelude::*;
use serde_json::{Value, json};

struct LeanOracle {
    _child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl LeanOracle {
    fn spawn() -> Option<Mutex<Self>> {
        let bin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../formal/lean/.lake/build/bin/chaft-oracle");
        let require = std::env::var("CHAFT_REQUIRE_LEAN_ORACLE").as_deref() == Ok("1");
        if !bin.is_file() {
            assert!(
                !require,
                "CHAFT_REQUIRE_LEAN_ORACLE=1 is set, but Lean oracle binary was not found at {}",
                bin.display()
            );
            return None;
        }
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("failed to spawn chaft-oracle");
        let stdin = BufWriter::new(child.stdin.take().expect("oracle stdin"));
        let stdout = BufReader::new(child.stdout.take().expect("oracle stdout"));
        Some(Mutex::new(Self {
            _child: child,
            stdin,
            stdout,
        }))
    }

    fn call(&mut self, req: &Value) -> Value {
        let mut line = serde_json::to_string(req).expect("serialize request");
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .expect("write to oracle");
        self.stdin.flush().expect("flush oracle stdin");

        let mut resp_line = String::new();
        let read = self
            .stdout
            .read_line(&mut resp_line)
            .expect("read oracle response");
        assert!(read > 0, "chaft-oracle closed stdout unexpectedly");
        serde_json::from_str(&resp_line).expect("parse oracle JSON response")
    }
}

fn oracle() -> Option<&'static Mutex<LeanOracle>> {
    static ORACLE: OnceLock<Option<Mutex<LeanOracle>>> = OnceLock::new();
    ORACLE.get_or_init(LeanOracle::spawn).as_ref()
}

fn call_oracle(req: &Value) -> Option<Value> {
    let lock = oracle()?;
    let mut guard = lock.lock().expect("oracle mutex poisoned");
    Some(guard.call(req))
}

fn role_str(role: WorkspaceRole) -> &'static str {
    match role {
        WorkspaceRole::Owner => "Owner",
        WorkspaceRole::Admin => "Admin",
        WorkspaceRole::Member => "Member",
        WorkspaceRole::Guest => "Guest",
    }
}

fn event_body_to_lean_json(body: &EventBody) -> Value {
    match body {
        EventBody::WorkspaceCreated { name } => json!({
            "kind": "WorkspaceCreated",
            "name": name,
        }),
        EventBody::MemberInvited {
            invitee_device_id,
            role,
        } => json!({
            "kind": "MemberInvited",
            "inviteeDeviceId": invitee_device_id.0,
            "role": role_str(*role),
        }),
        EventBody::MemberRoleUpdated {
            member_device_id,
            role,
        } => json!({
            "kind": "MemberRoleUpdated",
            "memberDeviceId": member_device_id.0,
            "role": role_str(*role),
        }),
        EventBody::MemberRemoved { removed_device_id } => json!({
            "kind": "MemberRemoved",
            "removedDeviceId": removed_device_id.0,
        }),
        EventBody::WorkspaceInviteCapabilityCreated {
            invite_id,
            role,
            max_claims,
            ..
        } => json!({
            "kind": "WorkspaceInviteCapabilityCreated",
            "inviteId": invite_id,
            "role": role_str(*role),
            "maxClaims": max_claims.unwrap_or(1),
        }),
        EventBody::WorkspaceInviteClaimed {
            invite_id,
            invitee_device_id,
            request_id,
        } => json!({
            "kind": "WorkspaceInviteClaimed",
            "inviteId": invite_id,
            "inviteeDeviceId": invitee_device_id.0,
            "requestId": request_id,
        }),
        EventBody::WorkspaceInviteResolved {
            invite_id,
            resolution,
        } => {
            let res_str = match resolution {
                WorkspaceInviteResolution::Revoked => "Revoked",
            };
            json!({
                "kind": "WorkspaceInviteResolved",
                "inviteId": invite_id,
                "resolution": res_str,
            })
        }
        EventBody::ChannelCreated {
            channel_id,
            name,
            is_private,
        } => json!({
            "kind": "ChannelCreated",
            "channelId": channel_id.0,
            "name": name,
            "isPrivate": is_private,
        }),
        EventBody::DirectMessageChannelCreated {
            channel_id,
            name,
            participant_device_ids,
        } => json!({
            "kind": "DirectMessageChannelCreated",
            "channelId": channel_id.0,
            "name": name,
            "participantDeviceIds": participant_device_ids.iter().map(|d| &d.0).collect::<Vec<_>>(),
        }),
        EventBody::ChannelMemberAdded {
            channel_id,
            member_device_id,
        } => json!({
            "kind": "ChannelMemberAdded",
            "channelId": channel_id.0,
            "memberDeviceId": member_device_id.0,
        }),
        EventBody::ChannelMemberRemoved {
            channel_id,
            member_device_id,
        } => json!({
            "kind": "ChannelMemberRemoved",
            "channelId": channel_id.0,
            "memberDeviceId": member_device_id.0,
        }),
        EventBody::MessageCreated {
            message_id,
            markdown,
            attachments: _,
        } => json!({
            "kind": "MessageCreated",
            "messageId": message_id.0,
            "markdown": markdown,
        }),
        EventBody::MessageEdited {
            message_id,
            markdown,
        } => json!({
            "kind": "MessageEdited",
            "messageId": message_id.0,
            "markdown": markdown,
        }),
        EventBody::MessageDeleted { message_id } => json!({
            "kind": "MessageDeleted",
            "messageId": message_id.0,
        }),
        other => panic_free_unreachable(other),
    }
}

fn panic_free_unreachable(body: &EventBody) -> Value {
    json!({ "kind": format!("Unsupported:{body:?}") })
}

fn signed_event_to_lean_json(ev: &SignedEvent) -> Value {
    json!({
        "eventId": ev.event_id.0,
        "workspaceId": ev.event.workspace_id.0,
        "channelId": ev.event.channel_id.as_ref().map(|c| &c.0),
        "authorDeviceId": ev.event.author_device_id.0,
        "parents": ev.event.parents.iter().map(|p| &p.0).collect::<Vec<_>>(),
        "timestamp": {
            "physicalMs": ev.event.timestamp.physical_ms,
            "logical": ev.event.timestamp.logical,
        },
        "body": event_body_to_lean_json(&ev.event.body),
    })
}

fn make_signed(
    ws: &WorkspaceId,
    channel: Option<&ChannelId>,
    author: &DeviceId,
    parents: Vec<EventId>,
    physical_ms: i64,
    logical: u32,
    body: EventBody,
) -> SignedEvent {
    let mut ev = SignableEvent::new(ws.clone(), channel.cloned(), author.clone(), body)
        .with_schema_version(SIGNABLE_EVENT_SCHEMA_VERSION_V2);
    ev.parents = parents;
    ev.timestamp = HybridTimestamp {
        physical_ms,
        logical,
    };
    let seed = u8::try_from((physical_ms.abs() % 250) + 1).unwrap_or(1);
    SignedEvent::from_author_signature(ev, vec![seed; 32], vec![seed.wrapping_add(3); 64])
}

#[derive(Debug, Clone)]
enum GenAction {
    InviteMember(usize, usize, WorkspaceRole, bool),
    UpdateRole(usize, usize, WorkspaceRole, bool),
    RemoveMember(usize, usize, bool),
    CreateChannel(usize, usize, bool, bool),
    CreateDm(usize, usize, usize, bool),
    AddChannelMember(usize, usize, usize, bool),
    RemoveChannelMember(usize, usize, usize, bool),
    PostMessage(usize, usize, usize, String, bool),
    EditMessage(usize, usize, usize, String, bool),
    DeleteMessage(usize, usize, usize, bool),
    CreateInviteCap(usize, usize, WorkspaceRole, u32, bool),
    ClaimInvite(usize, usize, usize, usize, bool),
    ResolveInvite(usize, usize, bool),
}

fn role_strategy() -> impl Strategy<Value = WorkspaceRole> {
    prop_oneof![
        Just(WorkspaceRole::Owner),
        Just(WorkspaceRole::Admin),
        Just(WorkspaceRole::Member),
        Just(WorkspaceRole::Guest),
    ]
}

fn action_strategy() -> impl Strategy<Value = GenAction> {
    prop_oneof![
        (0usize..4, 0usize..4, role_strategy(), any::<bool>())
            .prop_map(|(a, b, r, p)| GenAction::InviteMember(a, b, r, p)),
        (0usize..4, 0usize..4, role_strategy(), any::<bool>())
            .prop_map(|(a, b, r, p)| GenAction::UpdateRole(a, b, r, p)),
        (0usize..4, 0usize..4, any::<bool>())
            .prop_map(|(a, b, p)| GenAction::RemoveMember(a, b, p)),
        (0usize..4, 0usize..3, any::<bool>(), any::<bool>())
            .prop_map(|(a, c, priv_, p)| GenAction::CreateChannel(a, c, priv_, p)),
        (0usize..4, 0usize..4, 0usize..3, any::<bool>())
            .prop_map(|(a, b, c, p)| GenAction::CreateDm(a, b, c, p)),
        (0usize..4, 0usize..3, 0usize..4, any::<bool>())
            .prop_map(|(a, c, m, p)| GenAction::AddChannelMember(a, c, m, p)),
        (0usize..4, 0usize..3, 0usize..4, any::<bool>())
            .prop_map(|(a, c, m, p)| GenAction::RemoveChannelMember(a, c, m, p)),
        (
            0usize..4,
            0usize..3,
            0usize..4,
            "[a-z ]{1,16}",
            any::<bool>()
        )
            .prop_map(|(a, c, m, txt, p)| GenAction::PostMessage(a, c, m, txt, p)),
        (
            0usize..4,
            0usize..3,
            0usize..4,
            "[a-z ]{1,16}",
            any::<bool>()
        )
            .prop_map(|(a, c, m, txt, p)| GenAction::EditMessage(a, c, m, txt, p)),
        (0usize..4, 0usize..3, 0usize..4, any::<bool>())
            .prop_map(|(a, c, m, p)| GenAction::DeleteMessage(a, c, m, p)),
        (
            0usize..4,
            0usize..2,
            role_strategy(),
            1u32..=3,
            any::<bool>()
        )
            .prop_map(|(a, i, r, mc, p)| GenAction::CreateInviteCap(a, i, r, mc, p)),
        (0usize..4, 0usize..2, 0usize..4, 0usize..4, any::<bool>())
            .prop_map(|(a, i, d, req, p)| GenAction::ClaimInvite(a, i, d, req, p)),
        (0usize..4, 0usize..2, any::<bool>())
            .prop_map(|(a, i, p)| GenAction::ResolveInvite(a, i, p)),
    ]
}

fn build_event_from_action(
    ws: &WorkspaceId,
    devs: &[DeviceId],
    chans: &[ChannelId],
    msgs: &[MessageId],
    action: &GenAction,
    parents: Vec<EventId>,
    ts_ms: i64,
    logical: u32,
) -> SignedEvent {
    match action {
        GenAction::InviteMember(a, b, r, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::MemberInvited {
                invitee_device_id: devs[*b % devs.len()].clone(),
                role: *r,
            },
        ),
        GenAction::UpdateRole(a, b, r, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::MemberRoleUpdated {
                member_device_id: devs[*b % devs.len()].clone(),
                role: *r,
            },
        ),
        GenAction::RemoveMember(a, b, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::MemberRemoved {
                removed_device_id: devs[*b % devs.len()].clone(),
            },
        ),
        GenAction::CreateChannel(a, c, priv_, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::ChannelCreated {
                channel_id: chans[*c % chans.len()].clone(),
                name: format!("chan_{c}"),
                is_private: *priv_,
            },
        ),
        GenAction::CreateDm(a, b, c, _) => {
            let author = &devs[*a % devs.len()];
            let other_idx = if *b % devs.len() == *a % devs.len() {
                (*a + 1) % devs.len()
            } else {
                *b % devs.len()
            };
            let peer = &devs[other_idx];
            make_signed(
                ws,
                None,
                author,
                parents,
                ts_ms,
                logical,
                EventBody::DirectMessageChannelCreated {
                    channel_id: chans[*c % chans.len()].clone(),
                    name: format!("dm_{c}"),
                    participant_device_ids: vec![author.clone(), peer.clone()],
                },
            )
        }
        GenAction::AddChannelMember(a, c, m, _) => {
            let ch = &chans[*c % chans.len()];
            make_signed(
                ws,
                Some(ch),
                &devs[*a % devs.len()],
                parents,
                ts_ms,
                logical,
                EventBody::ChannelMemberAdded {
                    channel_id: ch.clone(),
                    member_device_id: devs[*m % devs.len()].clone(),
                },
            )
        }
        GenAction::RemoveChannelMember(a, c, m, _) => {
            let ch = &chans[*c % chans.len()];
            make_signed(
                ws,
                Some(ch),
                &devs[*a % devs.len()],
                parents,
                ts_ms,
                logical,
                EventBody::ChannelMemberRemoved {
                    channel_id: ch.clone(),
                    member_device_id: devs[*m % devs.len()].clone(),
                },
            )
        }
        GenAction::PostMessage(a, c, m, txt, _) => {
            let ch = &chans[*c % chans.len()];
            make_signed(
                ws,
                Some(ch),
                &devs[*a % devs.len()],
                parents,
                ts_ms,
                logical,
                EventBody::MessageCreated {
                    message_id: msgs[*m % msgs.len()].clone(),
                    markdown: txt.clone(),
                    attachments: Vec::new(),
                },
            )
        }
        GenAction::EditMessage(a, c, m, txt, _) => {
            let ch = &chans[*c % chans.len()];
            make_signed(
                ws,
                Some(ch),
                &devs[*a % devs.len()],
                parents,
                ts_ms,
                logical,
                EventBody::MessageEdited {
                    message_id: msgs[*m % msgs.len()].clone(),
                    markdown: txt.clone(),
                },
            )
        }
        GenAction::DeleteMessage(a, c, m, _) => {
            let ch = &chans[*c % chans.len()];
            make_signed(
                ws,
                Some(ch),
                &devs[*a % devs.len()],
                parents,
                ts_ms,
                logical,
                EventBody::MessageDeleted {
                    message_id: msgs[*m % msgs.len()].clone(),
                },
            )
        }
        GenAction::CreateInviteCap(a, i, role, max_claims, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::WorkspaceInviteCapabilityCreated {
                invite_id: format!("inv_{i}"),
                display_name: format!("Invite {i}"),
                role: *role,
                expires_at: "2030-01-01T00:00:00Z".to_owned(),
                capability_public_key: format!("cap_pk_{i}"),
                sync_expectation: "online".to_owned(),
                max_claims: Some(*max_claims),
            },
        ),
        GenAction::ClaimInvite(a, i, d, req, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::WorkspaceInviteClaimed {
                invite_id: format!("inv_{i}"),
                invitee_device_id: devs[*d % devs.len()].clone(),
                request_id: format!("req_{req}"),
            },
        ),
        GenAction::ResolveInvite(a, i, _) => make_signed(
            ws,
            None,
            &devs[*a % devs.len()],
            parents,
            ts_ms,
            logical,
            EventBody::WorkspaceInviteResolved {
                invite_id: format!("inv_{i}"),
                resolution: WorkspaceInviteResolution::Revoked,
            },
        ),
    }
}

fn action_links_parent(action: &GenAction) -> bool {
    match action {
        GenAction::InviteMember(_, _, _, p)
        | GenAction::UpdateRole(_, _, _, p)
        | GenAction::RemoveMember(_, _, p)
        | GenAction::CreateChannel(_, _, _, p)
        | GenAction::CreateDm(_, _, _, p)
        | GenAction::AddChannelMember(_, _, _, p)
        | GenAction::RemoveChannelMember(_, _, _, p)
        | GenAction::PostMessage(_, _, _, _, p)
        | GenAction::EditMessage(_, _, _, _, p)
        | GenAction::DeleteMessage(_, _, _, p)
        | GenAction::CreateInviteCap(_, _, _, _, p)
        | GenAction::ClaimInvite(_, _, _, _, p)
        | GenAction::ResolveInvite(_, _, p) => *p,
    }
}

fn apply_permutation(events: &[SignedEvent], keys: &[u64]) -> Vec<SignedEvent> {
    let mut indexed: Vec<(u64, usize, &SignedEvent)> = events
        .iter()
        .enumerate()
        .map(|(i, e)| (*keys.get(i).unwrap_or(&(i as u64)), i, e))
        .collect();
    indexed.sort_by_key(|(k, i, _)| (*k, *i));
    indexed.into_iter().map(|(_, _, e)| e.clone()).collect()
}

fn rust_state_summary(
    state: &WorkspaceState,
    applied: &[EventId],
    gaps: &[chaft_core::MissingHistoryGap],
) -> Value {
    let mut applied_sorted: Vec<String> = applied.iter().map(|e| e.0.clone()).collect();
    applied_sorted.sort();

    let mut roles_sorted: Vec<(String, &'static str)> = state
        .members
        .iter()
        .map(|(d, m)| (d.0.clone(), role_str(m.role)))
        .collect();
    roles_sorted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut channels_sorted: Vec<Value> = state
        .channels
        .iter()
        .map(|(cid, ch)| {
            let mut members: Vec<String> =
                ch.member_device_ids.iter().map(|d| d.0.clone()).collect();
            members.sort();
            json!({
                "channelId": cid.0,
                "name": ch.name,
                "isPrivate": ch.is_private,
                "memberDeviceIds": members,
                "directMessage": ch.direct_message,
            })
        })
        .collect();
    channels_sorted.sort_by(|a, b| a["channelId"].as_str().cmp(&b["channelId"].as_str()));

    let mut messages_sorted: Vec<Value> = state
        .messages
        .iter()
        .map(|(mid, m)| {
            json!({
                "messageId": mid.0,
                "channelId": m.channel_id.0,
                "authorEventId": m.author_event_id.0,
                "replyToMessageId": m.reply_to_message_id.as_ref().map(|r| &r.0),
                "markdown": m.markdown,
                "deleted": m.deleted,
            })
        })
        .collect();
    messages_sorted.sort_by(|a, b| a["messageId"].as_str().cmp(&b["messageId"].as_str()));

    let mut gaps_sorted: Vec<Value> = gaps
        .iter()
        .map(|g| {
            let mut mp: Vec<String> = g.missing_parent_ids.iter().map(|p| p.0.clone()).collect();
            mp.sort();
            json!({
                "eventId": g.event_id.0,
                "missingParentIds": mp,
            })
        })
        .collect();
    gaps_sorted.sort_by(|a, b| a["eventId"].as_str().cmp(&b["eventId"].as_str()));

    json!({
        "appliedEvents": applied_sorted,
        "roles": roles_sorted.into_iter().map(|(d, r)| json!({"deviceId": d, "role": r})).collect::<Vec<_>>(),
        "channels": channels_sorted,
        "messages": messages_sorted,
        "gaps": gaps_sorted,
    })
}

fn lean_state_summary(resp: &Value) -> Value {
    json!({
        "appliedEvents": resp["appliedEvents"],
        "roles": resp["roles"],
        "channels": resp["channels"],
        "messages": resp["messages"],
        "gaps": resp["gaps"],
    })
}

fn workspace_fixtures() -> (WorkspaceId, Vec<DeviceId>, Vec<ChannelId>, Vec<MessageId>) {
    let ws = WorkspaceId("ws_diff".to_owned());
    let devs = vec![
        DeviceId("dev_owner".to_owned()),
        DeviceId("dev_alice".to_owned()),
        DeviceId("dev_bob".to_owned()),
        DeviceId("dev_carol".to_owned()),
    ];
    let chans = vec![
        ChannelId("chn_0".to_owned()),
        ChannelId("chn_1".to_owned()),
        ChannelId("chn_2".to_owned()),
    ];
    let msgs = vec![
        MessageId("msg_0".to_owned()),
        MessageId("msg_1".to_owned()),
        MessageId("msg_2".to_owned()),
        MessageId("msg_3".to_owned()),
    ];
    (ws, devs, chans, msgs)
}

fn generate_dag(
    actions: &[GenAction],
    include_root: bool,
    inject_missing_parent: bool,
) -> (WorkspaceId, Vec<SignedEvent>) {
    let (ws, devs, chans, msgs) = workspace_fixtures();
    let mut events = Vec::new();
    let mut ts_ms = 1_000i64;
    if include_root {
        events.push(make_signed(
            &ws,
            None,
            &devs[0],
            Vec::new(),
            ts_ms,
            0,
            EventBody::WorkspaceCreated {
                name: "Diff Workspace".to_owned(),
            },
        ));
    }

    for (idx, action) in actions.iter().enumerate() {
        ts_ms += 10;
        let mut parents = Vec::new();
        if action_links_parent(action) && !events.is_empty() {
            let parent_idx = idx % events.len();
            parents.push(events[parent_idx].event_id.clone());
        }
        if inject_missing_parent && idx == actions.len().saturating_sub(1) {
            parents.push(EventId("evt_missing_parent_999".to_owned()));
        }
        let ev = build_event_from_action(
            &ws,
            &devs,
            &chans,
            &msgs,
            action,
            parents,
            ts_ms,
            u32::try_from(idx).unwrap_or(0),
        );
        events.push(ev);
    }
    (ws, events)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn proptest_apply_batch_dag_permutation_confluence_matches_lean_bec_model(
        actions in prop::collection::vec(action_strategy(), 2..12),
        include_root in prop_oneof![7 => Just(true), 1 => Just(false)],
        inject_missing_parent in prop_oneof![5 => Just(false), 1 => Just(true)],
        perm_keys_a in prop::collection::vec(any::<u64>(), 16),
        perm_keys_b in prop::collection::vec(any::<u64>(), 16),
    ) {
        let (ws, events) = generate_dag(&actions, include_root, inject_missing_parent);
        let perm_a = apply_permutation(&events, &perm_keys_a);
        let perm_b = apply_permutation(&events, &perm_keys_b);

        let mut rust_state_a = WorkspaceState::new(ws.clone());
        let rust_res_a = rust_state_a.apply_batch(&perm_a);

        let mut rust_state_b = WorkspaceState::new(ws.clone());
        let rust_res_b = rust_state_b.apply_batch(&perm_b);

        let Some(lean_resp_a) = call_oracle(&json!({
            "op": "bec_apply_batch",
            "workspaceId": ws.0,
            "events": perm_a.iter().map(signed_event_to_lean_json).collect::<Vec<_>>(),
        })) else {
            return Ok(());
        };
        let Some(lean_resp_b) = call_oracle(&json!({
            "op": "bec_apply_batch",
            "workspaceId": ws.0,
            "events": perm_b.iter().map(signed_event_to_lean_json).collect::<Vec<_>>(),
        })) else {
            return Ok(());
        };

        let lean_ok_a = lean_resp_a.get("ok").and_then(Value::as_bool).expect("ok");
        let lean_ok_b = lean_resp_b.get("ok").and_then(Value::as_bool).expect("ok");
        prop_assert_eq!(lean_ok_a, lean_ok_b);

        match (rust_res_a, rust_res_b) {
            (Ok(rep_a), Ok(rep_b)) => {
                prop_assert!(lean_ok_a, "rust ok but lean failed: {}", lean_resp_a);
                let summary_a = rust_state_summary(&rust_state_a, &rep_a.applied_events, &rep_a.gaps);
                let summary_b = rust_state_summary(&rust_state_b, &rep_b.applied_events, &rep_b.gaps);
                prop_assert_eq!(&summary_a, &summary_b, "Rust BEC confluence mismatch");

                let lean_a = lean_state_summary(&lean_resp_a);
                let lean_b = lean_state_summary(&lean_resp_b);
                prop_assert_eq!(&lean_a, &lean_b, "Lean BEC confluence mismatch");
                prop_assert_eq!(&summary_a, &lean_a, "Rust vs Lean apply_batch mismatch");
            }
            (Err(_), Err(_)) => {
                prop_assert!(!lean_ok_a, "rust failed but lean succeeded: {}", lean_resp_a);
            }
            _ => {
                prop_assert!(false, "Rust permutation confluence disagreement between ok/err");
            }
        }
    }

    #[test]
    fn proptest_trust_snapshot_auth_parity_matches_lean_bec_model(
        setup_actions in prop::collection::vec(action_strategy(), 1..10),
        target_action in action_strategy(),
        perm_keys in prop::collection::vec(any::<u64>(), 16),
    ) {
        let (ws, devs, chans, msgs) = workspace_fixtures();
        // Start with valid root + an initial member invite and public channel so snapshots are rich,
        // avoiding conflicting channel definitions in history so snapshot == history holds cleanly.
        let mut history = Vec::new();
        let root = make_signed(
            &ws,
            None,
            &devs[0],
            Vec::new(),
            1_000,
            0,
            EventBody::WorkspaceCreated {
                name: "Auth Workspace".to_owned(),
            },
        );
        history.push(root.clone());

        let mut seen_channel_creates = BTreeMap::<String, ()>::new();
        let mut ts_ms = 1_010i64;
        for (idx, act) in setup_actions.iter().enumerate() {
            // Avoid generating two different channel-creation events for the same channel_id in history
            // so we isolate pure trust-snapshot parity cleanly (channel conflicts are tested in apply_batch).
            match act {
                GenAction::CreateChannel(_, c, _, _) | GenAction::CreateDm(_, _, c, _) => {
                    let cid = chans[*c % chans.len()].0.clone();
                    if seen_channel_creates.contains_key(&cid) {
                        continue;
                    }
                    seen_channel_creates.insert(cid, ());
                }
                _ => {}
            }
            ts_ms += 10;
            let parents = if action_links_parent(act) {
                vec![history[idx % history.len()].event_id.clone()]
            } else {
                Vec::new()
            };
            history.push(build_event_from_action(
                &ws,
                &devs,
                &chans,
                &msgs,
                act,
                parents,
                ts_ms,
                u32::try_from(idx + 1).unwrap_or(1),
            ));
        }

        let permuted_history = apply_permutation(&history, &perm_keys);
        let target = build_event_from_action(
            &ws,
            &devs,
            &chans,
            &msgs,
            &target_action,
            Vec::new(),
            ts_ms + 100,
            99,
        );

        let Some(lean_resp) = call_oracle(&json!({
            "op": "bec_trust_snapshot_auth",
            "workspaceId": ws.0,
            "history": permuted_history.iter().map(signed_event_to_lean_json).collect::<Vec<_>>(),
            "targetEvent": signed_event_to_lean_json(&target),
        })) else {
            return Ok(());
        };
        prop_assert_eq!(lean_resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", lean_resp);

        let lean_hist_ok = lean_resp
            .get("historyAuthorized")
            .and_then(Value::as_bool)
            .expect("historyAuthorized");
        let lean_snap_ok = lean_resp
            .get("snapshotAuthorized")
            .and_then(Value::as_bool)
            .expect("snapshotAuthorized");

        let rust_hist_ok = authorize_event_with_history(&permuted_history, &target).is_ok();
        let (scoped_snap, _) =
            trust_snapshot_for_event_from_events(ws, &permuted_history, &target)
                .expect("trust_snapshot_for_event_from_events");
        let rust_snap_ok = authorize_event_with_trust_snapshot(&scoped_snap, &target).is_ok();

        prop_assert_eq!(rust_hist_ok, lean_hist_ok, "history auth mismatch: {}", lean_resp);
        prop_assert_eq!(rust_snap_ok, lean_snap_ok, "snapshot auth mismatch: {}", lean_resp);
        prop_assert_eq!(rust_hist_ok, rust_snap_ok, "history vs snapshot parity mismatch");
    }
}
