#![no_main]

use libfuzzer_sys::fuzz_target;
use prost::Message as _;

pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/chaft.v1.rs"));
}

fn fuzz_signed_event(payload: &[u8]) {
    if let Ok(ev) = chaft_wire::decode_event(payload) {
        let re = chaft_wire::encode_event(&ev);
        assert!(
            proto::EventEnvelope::decode(re.as_slice()).is_ok(),
            "prost-build EventEnvelope failed to decode chaft_wire::encode_event output"
        );
        let ev2 = chaft_wire::decode_event(&re)
            .expect("chaft_wire::decode_event failed on re-encoded SignedEvent");
        assert_eq!(ev2, ev, "SignedEvent round-trip diverged");
    }

    if let Ok(p) = proto::EventEnvelope::decode(payload) {
        let bytes = p.encode_to_vec();
        if let Ok(ev) = chaft_wire::decode_event(&bytes) {
            let re = chaft_wire::encode_event(&ev);
            assert!(
                proto::EventEnvelope::decode(re.as_slice()).is_ok(),
                "prost-build EventEnvelope failed to decode re-encoded SignedEvent from proto"
            );
            let ev2 = chaft_wire::decode_event(&re)
                .expect("chaft_wire::decode_event failed on re-encoded SignedEvent from proto");
            assert_eq!(ev2, ev, "SignedEvent round-trip from proto diverged");
        }
    }
}

fn assert_trust_snapshot_roundtrip(snap: &chaft_types::SignedTrustSnapshot) {
    let re = chaft_wire::encode_trust_snapshot(snap);
    assert!(
        re.starts_with(chaft_wire::TRUST_SNAPSHOT_WIRE_MAGIC),
        "encode_trust_snapshot output missing TRUST_SNAPSHOT_WIRE_MAGIC"
    );
    let proto_slice = &re[chaft_wire::TRUST_SNAPSHOT_WIRE_MAGIC.len()..];
    assert!(
        proto::SignedTrustSnapshot::decode(proto_slice).is_ok(),
        "prost-build SignedTrustSnapshot failed to decode encode_trust_snapshot payload"
    );

    let decoded_framed = chaft_wire::decode_trust_snapshot(&re)
        .expect("chaft_wire::decode_trust_snapshot failed on magic-framed output");
    assert_eq!(
        &decoded_framed, snap,
        "SignedTrustSnapshot framed round-trip diverged"
    );

    // NET-04 guard: unprefixed protobuf payloads (including 0x0A 0x7B where length=123 == '{')
    // must decode via protobuf rather than being misclassified as JSON.
    let decoded_unprefixed = chaft_wire::decode_trust_snapshot(proto_slice)
        .expect("chaft_wire::decode_trust_snapshot failed on unprefixed proto payload");
    assert_eq!(
        &decoded_unprefixed, snap,
        "SignedTrustSnapshot unprefixed round-trip diverged"
    );
}

fn fuzz_trust_snapshot(payload: &[u8]) {
    if let Ok(snap) = chaft_wire::decode_trust_snapshot(payload) {
        assert_trust_snapshot_roundtrip(&snap);
    }

    let raw_proto = payload
        .strip_prefix(chaft_wire::TRUST_SNAPSHOT_WIRE_MAGIC)
        .unwrap_or(payload);
    if let Ok(p) = proto::SignedTrustSnapshot::decode(raw_proto) {
        let bytes = p.encode_to_vec();
        let unprefixed_res = chaft_wire::decode_trust_snapshot(&bytes);

        let mut framed =
            Vec::with_capacity(chaft_wire::TRUST_SNAPSHOT_WIRE_MAGIC.len() + bytes.len());
        framed.extend_from_slice(chaft_wire::TRUST_SNAPSHOT_WIRE_MAGIC);
        framed.extend_from_slice(&bytes);
        let framed_res = chaft_wire::decode_trust_snapshot(&framed);

        match (unprefixed_res, framed_res) {
            (Ok(snap_unprefixed), Ok(snap_framed)) => {
                assert_eq!(
                    snap_unprefixed, snap_framed,
                    "unprefixed vs magic-framed SignedTrustSnapshot decode diverged"
                );
                assert_trust_snapshot_roundtrip(&snap_unprefixed);
            }
            (Err(_), Err(_)) => {}
            (Ok(_), Err(err)) => {
                panic!("unprefixed SignedTrustSnapshot decoded Ok, but magic-framed failed: {err}");
            }
            (Err(err), Ok(_)) => {
                panic!("magic-framed SignedTrustSnapshot decoded Ok, but unprefixed failed: {err}");
            }
        }
    }
}

fn fuzz_sync_request(payload: &[u8]) {
    if let Ok(req) = chaft_wire::decode_sync_request(payload) {
        let re = chaft_wire::encode_sync_request(&req);
        assert!(
            proto::SyncRequest::decode(re.as_slice()).is_ok(),
            "prost-build SyncRequest failed to decode chaft_wire::encode_sync_request output"
        );
        let req2 = chaft_wire::decode_sync_request(&re)
            .expect("chaft_wire::decode_sync_request failed on re-encoded SyncRequest");
        assert_eq!(req2, req, "SyncRequest round-trip diverged");
    }

    if let Ok(p) = proto::SyncRequest::decode(payload) {
        let bytes = p.encode_to_vec();
        let req = chaft_wire::decode_sync_request(&bytes)
            .expect("chaft_wire::decode_sync_request failed on prost-build SyncRequest bytes");
        let re = chaft_wire::encode_sync_request(&req);
        assert_eq!(
            re, bytes,
            "SyncRequest wire encoding diverged from prost-build"
        );
        let req2 = chaft_wire::decode_sync_request(&re)
            .expect("chaft_wire::decode_sync_request failed on re-encoded SyncRequest");
        assert_eq!(req2, req, "SyncRequest proto round-trip diverged");
    }
}

fn fuzz_sync_response(payload: &[u8]) {
    if let Ok(resp) = chaft_wire::decode_sync_response(payload) {
        let re = chaft_wire::encode_sync_response(&resp);
        assert!(
            proto::SyncResponse::decode(re.as_slice()).is_ok(),
            "prost-build SyncResponse failed to decode chaft_wire::encode_sync_response output"
        );
        let resp2 = chaft_wire::decode_sync_response(&re)
            .expect("chaft_wire::decode_sync_response failed on re-encoded SyncResponse");
        assert_eq!(resp2, resp, "SyncResponse round-trip diverged");
    }

    if let Ok(p) = proto::SyncResponse::decode(payload) {
        let bytes = p.encode_to_vec();
        let resp = chaft_wire::decode_sync_response(&bytes)
            .expect("chaft_wire::decode_sync_response failed on prost-build SyncResponse bytes");
        let re = chaft_wire::encode_sync_response(&resp);
        assert_eq!(
            re, bytes,
            "SyncResponse wire encoding diverged from prost-build"
        );
        let resp2 = chaft_wire::decode_sync_response(&re)
            .expect("chaft_wire::decode_sync_response failed on re-encoded SyncResponse");
        assert_eq!(resp2, resp, "SyncResponse proto round-trip diverged");
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&mode, payload)) = data.split_first() else {
        return;
    };

    match mode % 4 {
        0 => fuzz_signed_event(payload),
        1 => fuzz_trust_snapshot(payload),
        2 => fuzz_sync_request(payload),
        _ => fuzz_sync_response(payload),
    }
});
