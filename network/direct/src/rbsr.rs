use std::{
    cmp::Ordering,
    collections::{BTreeSet, HashSet},
};

use chaft_net::NetError;
use chaft_store::{EventStore, MAX_EVENT_STORE_PAGE_ROWS, RbsrBound};
use chaft_types::{EventId, is_canonical_event_id_str};
use chaft_wire::{WireRbsrBound, WireRbsrRange, WireRbsrRangeResult, WireSyncResponse};

use crate::{
    MAX_INVENTORY_EVENT_IDS_PER_PULL, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE,
    MAX_RBSR_PENDING_RANGES, MAX_RBSR_RANGES_PER_REQUEST, RBSR_FANOUT, RBSR_MAX_ROUNDS,
};

const RBSR_FINGERPRINT_DOMAIN: &[u8] = b"chaft-rbsr-fp-v1";
const RBSR_MAX_FINGERPRINT_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RbsrItem {
    pub physical_ms: i64,
    pub event_id: EventId,
}

impl Ord for RbsrItem {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.physical_ms, &self.event_id.0).cmp(&(other.physical_ms, &other.event_id.0))
    }
}

impl PartialOrd for RbsrItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RbsrReconcileDiff {
    pub local_event_ids: Vec<EventId>,
    pub remote_only_event_ids: Vec<EventId>,
    pub local_only_event_ids: Vec<EventId>,
    pub rounds: usize,
}

/// Loads sorted `(physical_ms, event_id)` RBSR items from `EventStore` using SQLite
/// `(physical_ms, event_id)` index scans without loading full `event_json` payloads.
pub fn load_sorted_rbsr_items_from_store(
    store: &EventStore,
    workspace_id: Option<&str>,
) -> Result<Vec<RbsrItem>, NetError> {
    load_sorted_rbsr_items_filtered(store, workspace_id, |_, _| true)
}

pub(crate) fn load_sorted_rbsr_items_filtered(
    store: &EventStore,
    workspace_id: Option<&str>,
    can_serve: impl Fn(&str, &EventId) -> bool,
) -> Result<Vec<RbsrItem>, NetError> {
    let workspace_ids = match workspace_id {
        Some(workspace_id) => vec![workspace_id.to_owned()],
        None => store
            .list_workspace_ids()
            .map_err(|error| NetError::Protocol(error.to_string()))?,
    };
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for ws in &workspace_ids {
        let mut cursor: Option<RbsrBound> = None;
        loop {
            let bounds = store
                .list_servable_events_in_rbsr_range(
                    ws,
                    cursor.as_ref(),
                    None,
                    MAX_EVENT_STORE_PAGE_ROWS,
                )
                .map_err(|error| NetError::Protocol(error.to_string()))?;
            let page_len = bounds.len();
            let last_bound = bounds.last().cloned();
            let mut added_any = false;
            for bound in bounds {
                if seen.insert(bound.event_id.clone()) {
                    added_any = true;
                    if can_serve(ws, &bound.event_id) {
                        items.push(RbsrItem {
                            physical_ms: bound.physical_ms,
                            event_id: bound.event_id,
                        });
                    }
                }
            }
            if !added_any || page_len < MAX_EVENT_STORE_PAGE_ROWS {
                break;
            }
            cursor = last_bound;
        }
    }
    if workspace_id.is_none() {
        items.sort();
    }
    Ok(items)
}

pub fn compute_rbsr_fingerprint(items: &[RbsrItem]) -> Vec<u8> {
    chaft_media::blake3_digest_stream(|hasher| {
        hasher.update(RBSR_FINGERPRINT_DOMAIN);
        hasher.update(&(items.len() as u64).to_le_bytes());
        for item in items {
            hasher.update(&item.physical_ms.to_le_bytes());
            hasher.update(&(item.event_id.0.len() as u64).to_le_bytes());
            hasher.update(item.event_id.0.as_bytes());
        }
    })
    .to_vec()
}

pub(crate) fn item_to_bound(item: &RbsrItem) -> WireRbsrBound {
    WireRbsrBound {
        physical_ms: item.physical_ms,
        event_id: item.event_id.0.clone(),
    }
}

pub(crate) fn compare_bound(left: &WireRbsrBound, right: &WireRbsrBound) -> Ordering {
    (left.physical_ms, left.event_id.as_str()).cmp(&(right.physical_ms, right.event_id.as_str()))
}

pub(crate) fn validate_rbsr_bound(bound: &WireRbsrBound) -> Result<(), NetError> {
    if !is_canonical_event_id_str(&bound.event_id) {
        return Err(NetError::Protocol(
            "rbsr bound contains non-canonical event id".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn validate_rbsr_bounds_pair(
    lower: Option<&WireRbsrBound>,
    upper: Option<&WireRbsrBound>,
) -> Result<(), NetError> {
    if let Some(lower) = lower {
        validate_rbsr_bound(lower)?;
    }
    if let Some(upper) = upper {
        validate_rbsr_bound(upper)?;
    }
    if let (Some(lower), Some(upper)) = (lower, upper)
        && compare_bound(lower, upper) != Ordering::Less
    {
        return Err(NetError::Protocol(
            "rbsr lower bound must be strictly less than upper bound".to_owned(),
        ));
    }
    Ok(())
}

pub(crate) fn slice_rbsr_items<'a>(
    sorted_items: &'a [RbsrItem],
    lower: Option<&WireRbsrBound>,
    upper: Option<&WireRbsrBound>,
) -> &'a [RbsrItem] {
    let start = match lower {
        Some(lb) => sorted_items.partition_point(|item| {
            (item.physical_ms, item.event_id.0.as_str()) < (lb.physical_ms, lb.event_id.as_str())
        }),
        None => 0,
    };
    let end = match upper {
        Some(ub) => sorted_items.partition_point(|item| {
            (item.physical_ms, item.event_id.0.as_str()) < (ub.physical_ms, ub.event_id.as_str())
        }),
        None => sorted_items.len(),
    };
    if start >= end {
        &[]
    } else {
        &sorted_items[start..end]
    }
}

pub fn validate_rbsr_request_ranges(ranges: &[WireRbsrRange]) -> Result<(), NetError> {
    if ranges.is_empty() {
        return Err(NetError::Protocol(
            "rbsr-reconcile requires at least one range".to_owned(),
        ));
    }
    if ranges.len() > MAX_RBSR_RANGES_PER_REQUEST {
        return Err(NetError::Protocol(format!(
            "rbsr-reconcile range count {} exceeds max {}",
            ranges.len(),
            MAX_RBSR_RANGES_PER_REQUEST
        )));
    }
    for (idx, range) in ranges.iter().enumerate() {
        validate_rbsr_bounds_pair(range.lower_bound.as_ref(), range.upper_bound.as_ref())?;
        if range.fingerprint.len() > RBSR_MAX_FINGERPRINT_BYTES {
            return Err(NetError::Protocol(
                "rbsr-reconcile fingerprint exceeds max length".to_owned(),
            ));
        }
        if idx > 0 {
            let prev = &ranges[idx - 1];
            match (&prev.upper_bound, &range.lower_bound) {
                (Some(prev_upper), Some(next_lower))
                    if compare_bound(prev_upper, next_lower) != Ordering::Greater => {}
                _ => {
                    return Err(NetError::Protocol(
                        "rbsr-reconcile request ranges must be strictly sorted and non-overlapping"
                            .to_owned(),
                    ));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn evaluate_rbsr_ranges(
    sorted_items: &[RbsrItem],
    ranges: &[WireRbsrRange],
    leaf_threshold: usize,
) -> Result<Vec<WireRbsrRangeResult>, NetError> {
    let leaf_threshold = leaf_threshold.clamp(1, MAX_INVENTORY_EVENT_IDS_PER_RESPONSE);
    let mut results = Vec::with_capacity(ranges.len());

    for range in ranges {
        let slice = slice_rbsr_items(
            sorted_items,
            range.lower_bound.as_ref(),
            range.upper_bound.as_ref(),
        );
        let local_count = slice.len() as u64;
        let local_fp = compute_rbsr_fingerprint(slice);

        if local_count == range.count && local_fp == range.fingerprint {
            results.push(WireRbsrRangeResult {
                lower_bound: range.lower_bound.clone(),
                upper_bound: range.upper_bound.clone(),
                matched: true,
                fingerprint: local_fp,
                count: local_count,
                subranges: Vec::new(),
                event_ids: Vec::new(),
            });
            continue;
        }

        if slice.len() <= leaf_threshold {
            results.push(WireRbsrRangeResult {
                lower_bound: range.lower_bound.clone(),
                upper_bound: range.upper_bound.clone(),
                matched: false,
                fingerprint: local_fp,
                count: local_count,
                subranges: Vec::new(),
                event_ids: slice.iter().map(|item| item.event_id.0.clone()).collect(),
            });
            continue;
        }

        let fanout = RBSR_FANOUT.min(slice.len()).max(2);
        let mut subranges = Vec::with_capacity(fanout);
        for part in 0..fanout {
            let start_idx = part * slice.len() / fanout;
            let end_idx = (part + 1) * slice.len() / fanout;
            let sub_slice = &slice[start_idx..end_idx];
            let sub_lower = if part == 0 {
                range.lower_bound.clone()
            } else {
                Some(item_to_bound(&slice[start_idx]))
            };
            let sub_upper = if part + 1 == fanout {
                range.upper_bound.clone()
            } else {
                Some(item_to_bound(&slice[end_idx]))
            };
            subranges.push(WireRbsrRange {
                lower_bound: sub_lower,
                upper_bound: sub_upper,
                fingerprint: compute_rbsr_fingerprint(sub_slice),
                count: sub_slice.len() as u64,
            });
        }

        results.push(WireRbsrRangeResult {
            lower_bound: range.lower_bound.clone(),
            upper_bound: range.upper_bound.clone(),
            matched: false,
            fingerprint: local_fp,
            count: local_count,
            subranges,
            event_ids: Vec::new(),
        });
    }

    #[cfg(feature = "formal-trace")]
    if !ranges.is_empty() {
        crate::formal_trace::emit(&serde_json::json!({
            "action": "RbsrStep",
        }));
    }

    Ok(results)
}

pub struct RbsrClientSession {
    sorted_items: Vec<RbsrItem>,
    local_id_set: HashSet<EventId>,
    pending_ranges: Vec<(Option<WireRbsrBound>, Option<WireRbsrBound>)>,
    remote_only_event_ids: BTreeSet<EventId>,
    local_only_event_ids: BTreeSet<EventId>,
    rounds: usize,
}

impl RbsrClientSession {
    pub fn new(mut items: Vec<RbsrItem>) -> Self {
        items.sort();
        items.dedup_by(|left, right| left.event_id == right.event_id);
        let local_id_set = items.iter().map(|item| item.event_id.clone()).collect();
        Self {
            sorted_items: items,
            local_id_set,
            pending_ranges: vec![(None, None)],
            remote_only_event_ids: BTreeSet::new(),
            local_only_event_ids: BTreeSet::new(),
            rounds: 0,
        }
    }

    pub fn next_batch(&mut self) -> Result<Option<Vec<WireRbsrRange>>, NetError> {
        if self.pending_ranges.is_empty() {
            return Ok(None);
        }
        if self.rounds >= RBSR_MAX_ROUNDS {
            return Err(NetError::Protocol(format!(
                "rbsr reconciliation exceeded max rounds {RBSR_MAX_ROUNDS}"
            )));
        }
        self.rounds += 1;

        self.pending_ranges
            .sort_by(|left, right| match (left.0.as_ref(), right.0.as_ref()) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Less,
                (Some(_), None) => Ordering::Greater,
                (Some(a), Some(b)) => compare_bound(a, b),
            });
        let take_count = self.pending_ranges.len().min(MAX_RBSR_RANGES_PER_REQUEST);
        let batch = self
            .pending_ranges
            .drain(..take_count)
            .map(|(lower_bound, upper_bound)| {
                let slice = slice_rbsr_items(
                    &self.sorted_items,
                    lower_bound.as_ref(),
                    upper_bound.as_ref(),
                );
                WireRbsrRange {
                    lower_bound,
                    upper_bound,
                    fingerprint: compute_rbsr_fingerprint(slice),
                    count: slice.len() as u64,
                }
            })
            .collect();
        Ok(Some(batch))
    }

    pub fn apply_batch_results(
        &mut self,
        sent_ranges: &[WireRbsrRange],
        response: &WireSyncResponse,
    ) -> Result<(), NetError> {
        if response.rbsr_results.len() != sent_ranges.len() {
            return Err(NetError::Protocol(format!(
                "peer returned {} rbsr results for {} requested ranges",
                response.rbsr_results.len(),
                sent_ranges.len()
            )));
        }

        for (sent, result) in sent_ranges.iter().zip(response.rbsr_results.iter()) {
            if result.lower_bound != sent.lower_bound || result.upper_bound != sent.upper_bound {
                return Err(NetError::Protocol(
                    "peer returned rbsr result with mismatched range bounds".to_owned(),
                ));
            }
            let local_slice = slice_rbsr_items(
                &self.sorted_items,
                sent.lower_bound.as_ref(),
                sent.upper_bound.as_ref(),
            );
            let local_fp = compute_rbsr_fingerprint(local_slice);
            let local_count = local_slice.len() as u64;

            if result.matched {
                if !result.subranges.is_empty() || !result.event_ids.is_empty() {
                    return Err(NetError::Protocol(
                        "peer returned matched rbsr result with non-empty subranges or event_ids"
                            .to_owned(),
                    ));
                }
                if result.count != local_count || result.fingerprint != local_fp {
                    return Err(NetError::Protocol(
                        "peer claimed matched rbsr range despite differing count or fingerprint"
                            .to_owned(),
                    ));
                }
                continue;
            }

            if !result.subranges.is_empty() && !result.event_ids.is_empty() {
                return Err(NetError::Protocol(
                    "peer returned both subranges and leaf event_ids for rbsr range".to_owned(),
                ));
            }

            if !result.subranges.is_empty() {
                if result.subranges.len() > MAX_RBSR_RANGES_PER_REQUEST {
                    return Err(NetError::Protocol(format!(
                        "peer returned {} rbsr subranges exceeding max {}",
                        result.subranges.len(),
                        MAX_RBSR_RANGES_PER_REQUEST
                    )));
                }
                validate_rbsr_subrange_partition(
                    sent.lower_bound.as_ref(),
                    sent.upper_bound.as_ref(),
                    &result.subranges,
                )?;
                let mut sum_counts = 0u64;
                for sub in &result.subranges {
                    sum_counts = sum_counts.checked_add(sub.count).ok_or_else(|| {
                        NetError::Protocol("rbsr subrange count sum overflow".to_owned())
                    })?;
                }
                if sum_counts != result.count {
                    return Err(NetError::Protocol(
                        "peer returned rbsr subranges whose counts do not sum to range count"
                            .to_owned(),
                    ));
                }
                for sub in &result.subranges {
                    if sub.fingerprint.is_empty()
                        || sub.fingerprint.len() > RBSR_MAX_FINGERPRINT_BYTES
                    {
                        return Err(NetError::Protocol(
                            "peer returned invalid rbsr subrange fingerprint length".to_owned(),
                        ));
                    }
                    let sub_slice = slice_rbsr_items(
                        &self.sorted_items,
                        sub.lower_bound.as_ref(),
                        sub.upper_bound.as_ref(),
                    );
                    let sub_local_count = sub_slice.len() as u64;
                    let sub_local_fp = compute_rbsr_fingerprint(sub_slice);
                    if sub.count == sub_local_count && sub.fingerprint == sub_local_fp {
                        continue;
                    }
                    if sub.count == 0 {
                        for item in sub_slice {
                            if self.local_only_event_ids.len() >= MAX_INVENTORY_EVENT_IDS_PER_PULL {
                                return Err(NetError::Protocol(format!(
                                    "rbsr local-only diff exceeds max {MAX_INVENTORY_EVENT_IDS_PER_PULL} events"
                                )));
                            }
                            self.local_only_event_ids.insert(item.event_id.clone());
                        }
                        continue;
                    }
                    if self.pending_ranges.len() >= MAX_RBSR_PENDING_RANGES {
                        return Err(NetError::Protocol(format!(
                            "rbsr pending range queue exceeded max {MAX_RBSR_PENDING_RANGES}"
                        )));
                    }
                    self.pending_ranges
                        .push((sub.lower_bound.clone(), sub.upper_bound.clone()));
                }
                continue;
            }

            if result.event_ids.len() > MAX_INVENTORY_EVENT_IDS_PER_RESPONSE {
                return Err(NetError::Protocol(format!(
                    "peer returned {} rbsr leaf event_ids exceeding max {}",
                    result.event_ids.len(),
                    MAX_INVENTORY_EVENT_IDS_PER_RESPONSE
                )));
            }
            if result.count != result.event_ids.len() as u64 {
                return Err(NetError::Protocol(
                    "peer returned rbsr leaf result whose count does not match event_ids length"
                        .to_owned(),
                ));
            }

            let mut remote_in_range = HashSet::with_capacity(result.event_ids.len());
            for raw_id in &result.event_ids {
                if !is_canonical_event_id_str(raw_id) {
                    return Err(NetError::Protocol(
                        "peer returned non-canonical rbsr event id".to_owned(),
                    ));
                }
                let event_id = EventId(raw_id.clone());
                if !remote_in_range.insert(event_id.clone()) {
                    return Err(NetError::Protocol(format!(
                        "peer returned duplicate rbsr event id {event_id}"
                    )));
                }
                if !self.local_id_set.contains(&event_id) {
                    if self.remote_only_event_ids.len() >= MAX_INVENTORY_EVENT_IDS_PER_PULL {
                        return Err(NetError::Protocol(format!(
                            "rbsr remote-only diff exceeds max {MAX_INVENTORY_EVENT_IDS_PER_PULL} events"
                        )));
                    }
                    self.remote_only_event_ids.insert(event_id);
                }
            }
            for item in local_slice {
                if !remote_in_range.contains(&item.event_id) {
                    if self.local_only_event_ids.len() >= MAX_INVENTORY_EVENT_IDS_PER_PULL {
                        return Err(NetError::Protocol(format!(
                            "rbsr local-only diff exceeds max {MAX_INVENTORY_EVENT_IDS_PER_PULL} events"
                        )));
                    }
                    self.local_only_event_ids.insert(item.event_id.clone());
                }
            }
        }

        Ok(())
    }

    pub fn finish(self) -> Result<RbsrReconcileDiff, NetError> {
        if !self.pending_ranges.is_empty() {
            return Err(NetError::Protocol(
                "rbsr reconciliation did not complete".to_owned(),
            ));
        }
        Ok(RbsrReconcileDiff {
            local_event_ids: self
                .sorted_items
                .into_iter()
                .map(|item| item.event_id)
                .collect(),
            remote_only_event_ids: self.remote_only_event_ids.into_iter().collect(),
            local_only_event_ids: self.local_only_event_ids.into_iter().collect(),
            rounds: self.rounds,
        })
    }
}

fn validate_rbsr_subrange_partition(
    parent_lower: Option<&WireRbsrBound>,
    parent_upper: Option<&WireRbsrBound>,
    subranges: &[WireRbsrRange],
) -> Result<(), NetError> {
    if subranges.len() < 2 {
        return Err(NetError::Protocol(
            "rbsr subrange split must contain at least 2 subranges".to_owned(),
        ));
    }
    if subranges[0].lower_bound.as_ref() != parent_lower {
        return Err(NetError::Protocol(
            "rbsr subrange partition lower bound does not match parent".to_owned(),
        ));
    }
    if subranges.last().and_then(|last| last.upper_bound.as_ref()) != parent_upper {
        return Err(NetError::Protocol(
            "rbsr subrange partition upper bound does not match parent".to_owned(),
        ));
    }
    for (idx, sub) in subranges.iter().enumerate() {
        validate_rbsr_bounds_pair(sub.lower_bound.as_ref(), sub.upper_bound.as_ref())?;
        if idx + 1 < subranges.len() && sub.upper_bound != subranges[idx + 1].lower_bound {
            return Err(NetError::Protocol(
                "rbsr subrange partition is not contiguous".to_owned(),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn rbsr_client_session_keeps_batches_strictly_sorted_past_128_pending_ranges() {
        let count = 2000usize;
        let server_items: Vec<RbsrItem> = (0..count)
            .map(|i| RbsrItem {
                physical_ms: (i as i64) * 10,
                event_id: EventId(format!("evt_{i:064x}")),
            })
            .collect();
        let client_items: Vec<RbsrItem> = server_items
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 7 != 0)
            .map(|(_, item)| item.clone())
            .collect();

        let mut session = RbsrClientSession::new(client_items);
        let mut saw_multi_batch = false;
        while let Some(batch) = session.next_batch().unwrap() {
            if session.pending_ranges.len() > MAX_RBSR_RANGES_PER_REQUEST {
                saw_multi_batch = true;
            }
            validate_rbsr_request_ranges(&batch).unwrap();
            let results = evaluate_rbsr_ranges(&server_items, &batch, 4).unwrap();
            let response = WireSyncResponse {
                event_ids: Vec::new(),
                events: Vec::new(),
                error: None,
                blobs: Vec::new(),
                blob_descriptors: Vec::new(),
                blob_availability: Vec::new(),
                event_envelopes: Vec::new(),
                inventory_total_count: None,
                inventory_next_cursor: None,
                rbsr_results: results,
                peer_capabilities: None,
            };
            session.apply_batch_results(&batch, &response).unwrap();
        }
        assert!(
            saw_multi_batch || session.rounds > 4,
            "expected multi-batch fanout traversal"
        );
        let diff = session.finish().unwrap();
        assert_eq!(diff.local_only_event_ids.len(), 0);
        assert_eq!(diff.remote_only_event_ids.len(), count.div_ceil(7));
    }
}
