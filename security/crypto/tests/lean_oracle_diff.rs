use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chaft_crypto::{
    ContentKey, attachment_blob_aad_v2, message_markdown_aad_v2, seal_attachment_blob,
    seal_message_markdown,
};
use chaft_types::{ChannelId, MessageId, WorkspaceId};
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

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn biased_id_strategy() -> impl Strategy<Value = String> {
    let special = prop_oneof![
        Just(String::new()),
        Just(":".to_owned()),
        Just("\0".to_owned()),
        Just("/channel/".to_owned()),
        Just("a:b:c".to_owned()),
        Just("ws\0/channel/1:2".to_owned()),
        Just("🔑/channel/αβγ:\0".to_owned()),
        Just("日本語:テスト\0".to_owned()),
    ];
    let random = prop::string::string_regex("[a-zA-Z0-9_:/\u{0000}\u{00e9}\u{1f511}]{0,32}")
        .expect("valid regex");
    prop_oneof![
        3 => special,
        2 => random,
        2 => any::<String>(),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn proptest_message_markdown_aad_v2_matches_lean_green_model(
        ws in biased_id_strategy(),
        ch in biased_id_strategy(),
        msg in biased_id_strategy(),
        key_id in biased_id_strategy(),
        pt_len in prop_oneof![Just(0u64), Just(1u64), 0u64..100_000u64, any::<u64>()],
    ) {
        let Some(resp) = call_oracle(&json!({
            "op": "crypto_aad_v2",
            "kind": "message_markdown",
            "workspaceId": ws,
            "channelId": ch,
            "messageId": msg,
            "keyId": key_id,
            "plaintextByteLen": pt_len,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", resp);
        let lean_hex = resp.get("aadHex").and_then(Value::as_str).expect("aadHex");
        let rust_aad = message_markdown_aad_v2(
            &WorkspaceId(ws),
            &ChannelId(ch),
            &MessageId(msg),
            &key_id,
            pt_len,
        );
        prop_assert_eq!(to_hex(&rust_aad), lean_hex);
    }

    #[test]
    fn proptest_attachment_blob_aad_v2_matches_lean_green_model(
        ws in biased_id_strategy(),
        ch in biased_id_strategy(),
        att_id in biased_id_strategy(),
        att_idx in prop_oneof![Just(0usize), Just(1usize), 0usize..1024usize],
        key_id in biased_id_strategy(),
        pt_len in prop_oneof![Just(0u64), Just(1u64), 0u64..1_000_000u64, any::<u64>()],
    ) {
        let Some(resp) = call_oracle(&json!({
            "op": "crypto_aad_v2",
            "kind": "attachment_blob",
            "workspaceId": ws,
            "channelId": ch,
            "attachmentId": att_id,
            "attachmentIndex": att_idx as u64,
            "keyId": key_id,
            "plaintextByteLen": pt_len,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(resp.get("ok").and_then(Value::as_bool), Some(true), "resp: {}", resp);
        let lean_hex = resp.get("aadHex").and_then(Value::as_str).expect("aadHex");
        let rust_aad = attachment_blob_aad_v2(
            &WorkspaceId(ws),
            &ChannelId(ch),
            &att_id,
            att_idx,
            &key_id,
            pt_len,
        );
        prop_assert_eq!(to_hex(&rust_aad), lean_hex);
    }

    #[test]
    fn proptest_seal_entrypoints_emit_lean_v2_aad(
        ws in biased_id_strategy(),
        ch in biased_id_strategy(),
        msg in biased_id_strategy(),
        key_id in biased_id_strategy(),
        markdown in "[a-zA-Z0-9 :\0\u{1f511}]{0,64}",
        att_idx in 0u32..16u32,
        blob in prop::collection::vec(any::<u8>(), 0..64),
    ) {
        let key = ContentKey::from_bytes([7u8; 32]);
        let ws_id = WorkspaceId(ws.clone());
        let ch_id = ChannelId(ch.clone());
        let msg_id = MessageId(msg.clone());

        let sealed_md = seal_message_markdown(&key_id, &key, &ws_id, &ch_id, &msg_id, &markdown)
            .expect("seal markdown");
        let Some(resp_md) = call_oracle(&json!({
            "op": "crypto_aad_v2",
            "kind": "message_markdown",
            "workspaceId": ws,
            "channelId": ch,
            "messageId": msg,
            "keyId": key_id,
            "plaintextByteLen": markdown.len() as u64,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(
            to_hex(&sealed_md.aad),
            resp_md.get("aadHex").and_then(Value::as_str).expect("aadHex")
        );

        let sealed_att = seal_attachment_blob(&key_id, &key, &ws_id, &ch_id, &msg_id, att_idx, &blob)
            .expect("seal attachment");
        let Some(resp_att) = call_oracle(&json!({
            "op": "crypto_aad_v2",
            "kind": "attachment_blob",
            "workspaceId": ws,
            "channelId": ch,
            "attachmentId": msg,
            "attachmentIndex": u64::from(att_idx),
            "keyId": key_id,
            "plaintextByteLen": blob.len() as u64,
        })) else {
            return Ok(());
        };
        prop_assert_eq!(
            to_hex(&sealed_att.aad),
            resp_att.get("aadHex").and_then(Value::as_str).expect("aadHex")
        );
        prop_assert_ne!(sealed_md.aad, sealed_att.aad);
    }
}
