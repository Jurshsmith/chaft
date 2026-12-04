use std::{collections::BTreeMap, fmt};

use chaft_types::{
    THRESHOLD_GOVERNANCE_MAX_GUARDIANS, THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES,
    THRESHOLD_GOVERNANCE_SIGNATURE_BYTES, ThresholdGovernanceAction, WorkspaceId,
};
use curve25519_dalek::{
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
};
use ed25519_dalek::{Signature, VerifyingKey};
use getrandom::SysRng;
use rand_core::{Rng, UnwrapErr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::{CryptoError, encode_length_prefixed_aad};

pub const FROST_ED25519_DOMAIN: &[u8] = b"chaft:v1:frost-ed25519:";
pub const THRESHOLD_GOVERNANCE_DOMAIN: &[u8] = b"chaft:v1:threshold-gov:";

const FROST_COMMITMENT_AND_SHARE_MAGIC: &[u8; 8] = b"CHFTFR01";

#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct FrostParticipantShare {
    pub index: u16,
    secret_share: [u8; 32],
    pub public_share: [u8; 32],
}

impl fmt::Debug for FrostParticipantShare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrostParticipantShare")
            .field("index", &self.index)
            .field("secret_share", &"[REDACTED]")
            .field("public_share", &self.public_share)
            .finish()
    }
}

impl FrostParticipantShare {
    pub fn from_parts(
        index: u16,
        secret_share: [u8; 32],
        public_share: [u8; 32],
    ) -> Result<Self, CryptoError> {
        if index == 0 {
            return Err(CryptoError::InvalidThresholdParticipant(index));
        }
        let secret_scalar = decode_canonical_scalar(&secret_share)?;
        let expected_point = EdwardsPoint::mul_base(&secret_scalar);
        let actual_point = decode_torsion_free_point(&public_share)?;
        if expected_point != actual_point {
            return Err(CryptoError::InvalidThresholdPoint);
        }
        Ok(Self {
            index,
            secret_share,
            public_share,
        })
    }

    pub fn secret_share_bytes(&self) -> &[u8; 32] {
        &self.secret_share
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrostKeyPackage {
    pub threshold: u16,
    pub total: u16,
    pub group_verifying_key: [u8; 32],
    pub commitments: Vec<[u8; 32]>,
    pub shares: Vec<FrostParticipantShare>,
}

#[derive(PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct FrostSigningNonces {
    pub index: u16,
    d: [u8; 32],
    e: [u8; 32],
}

impl fmt::Debug for FrostSigningNonces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrostSigningNonces")
            .field("index", &self.index)
            .field("d", &"[REDACTED]")
            .field("e", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrostNonceCommitment {
    pub index: u16,
    pub hiding: [u8; 32],
    pub binding: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrostSignatureShare {
    pub index: u16,
    pub z: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrostCommitmentAndShare {
    pub commitment: FrostNonceCommitment,
    pub signature_share: FrostSignatureShare,
    pub signing_commitments: Vec<FrostNonceCommitment>,
}

impl FrostCommitmentAndShare {
    pub fn to_bytes(&self) -> Result<Vec<u8>, CryptoError> {
        let count = u16::try_from(self.signing_commitments.len())
            .map_err(|_| CryptoError::InvalidThresholdParameters("too many signing commitments"))?;
        if count == 0 || usize::from(count) > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
            return Err(CryptoError::InvalidThresholdParameters(
                "signing commitment count out of bounds",
            ));
        }
        let mut out = Vec::with_capacity(8 + 66 + 34 + 2 + usize::from(count) * 66);
        out.extend_from_slice(FROST_COMMITMENT_AND_SHARE_MAGIC);
        encode_commitment(&mut out, &self.commitment);
        out.extend_from_slice(&self.signature_share.index.to_le_bytes());
        out.extend_from_slice(&self.signature_share.z);
        out.extend_from_slice(&count.to_le_bytes());
        for commitment in &self.signing_commitments {
            encode_commitment(&mut out, commitment);
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        // Minimum: 8 magic + 66 commitment + 34 sig_share + 2 count + 66 (1 commitment)
        if bytes.len() < 8 + 66 + 34 + 2 + 66 || &bytes[..8] != FROST_COMMITMENT_AND_SHARE_MAGIC {
            return Err(CryptoError::InvalidThresholdShareEncoding);
        }
        let mut offset = 8;
        let commitment = decode_commitment(&bytes[offset..offset + 66])?;
        offset += 66;
        let share_index = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        offset += 2;
        if share_index == 0 || commitment.index != share_index {
            return Err(CryptoError::InvalidThresholdParticipant(share_index));
        }
        let mut z = [0u8; 32];
        z.copy_from_slice(&bytes[offset..offset + 32]);
        let _ = decode_canonical_scalar(&z)?;
        offset += 32;
        let count = usize::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]));
        offset += 2;
        if count == 0 || count > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
            return Err(CryptoError::InvalidThresholdShareEncoding);
        }
        let expected_len = offset + count * 66;
        if bytes.len() != expected_len {
            return Err(CryptoError::InvalidThresholdShareEncoding);
        }
        let mut signing_commitments = Vec::with_capacity(count);
        for _ in 0..count {
            signing_commitments.push(decode_commitment(&bytes[offset..offset + 66])?);
            offset += 66;
        }
        let _ = normalize_commitments(&signing_commitments)?;
        if !signing_commitments.iter().any(|c| c == &commitment) {
            return Err(CryptoError::InvalidThresholdShareEncoding);
        }
        Ok(Self {
            commitment,
            signature_share: FrostSignatureShare {
                index: share_index,
                z,
            },
            signing_commitments,
        })
    }
}

fn encode_commitment(out: &mut Vec<u8>, commitment: &FrostNonceCommitment) {
    out.extend_from_slice(&commitment.index.to_le_bytes());
    out.extend_from_slice(&commitment.hiding);
    out.extend_from_slice(&commitment.binding);
}

fn decode_commitment(slice: &[u8]) -> Result<FrostNonceCommitment, CryptoError> {
    if slice.len() != 66 {
        return Err(CryptoError::InvalidThresholdShareEncoding);
    }
    let index = u16::from_le_bytes([slice[0], slice[1]]);
    if index == 0 {
        return Err(CryptoError::InvalidThresholdParticipant(index));
    }
    let mut hiding = [0u8; 32];
    hiding.copy_from_slice(&slice[2..34]);
    let mut binding = [0u8; 32];
    binding.copy_from_slice(&slice[34..66]);
    decode_torsion_free_point(&hiding)?;
    decode_torsion_free_point(&binding)?;
    Ok(FrostNonceCommitment {
        index,
        hiding,
        binding,
    })
}

fn random_nonzero_scalar() -> Scalar {
    let mut rng = UnwrapErr(SysRng);
    loop {
        let mut wide = [0u8; 64];
        rng.fill_bytes(&mut wide);
        let scalar = Scalar::from_bytes_mod_order_wide(&wide);
        wide.zeroize();
        if scalar != Scalar::ZERO {
            return scalar;
        }
    }
}

fn decode_torsion_free_point(bytes: &[u8; 32]) -> Result<EdwardsPoint, CryptoError> {
    let compressed = CompressedEdwardsY(*bytes);
    let point = compressed
        .decompress()
        .ok_or(CryptoError::InvalidThresholdPoint)?;
    if point.compress().as_bytes() != bytes || point.is_small_order() || !point.is_torsion_free() {
        return Err(CryptoError::InvalidThresholdPoint);
    }
    Ok(point)
}

fn decode_canonical_scalar(bytes: &[u8; 32]) -> Result<Scalar, CryptoError> {
    Option::<Scalar>::from(Scalar::from_canonical_bytes(*bytes))
        .ok_or(CryptoError::InvalidThresholdScalar)
}

pub fn validate_ed25519_verifying_key(bytes: &[u8]) -> Result<[u8; 32], CryptoError> {
    let arr: [u8; THRESHOLD_GOVERNANCE_PUBLIC_KEY_BYTES] = bytes
        .try_into()
        .map_err(|_| CryptoError::InvalidThresholdPoint)?;
    let _ = decode_torsion_free_point(&arr)?;
    let vk = VerifyingKey::from_bytes(&arr).map_err(|_| CryptoError::InvalidThresholdPoint)?;
    if vk.is_weak() {
        return Err(CryptoError::InvalidThresholdPoint);
    }
    Ok(arr)
}

pub fn frost_keygen_dealer(threshold: u16, total: u16) -> Result<FrostKeyPackage, CryptoError> {
    if threshold == 0 {
        return Err(CryptoError::InvalidThresholdParameters(
            "threshold must be >= 1",
        ));
    }
    if total < threshold {
        return Err(CryptoError::InvalidThresholdParameters(
            "total participants must be >= threshold",
        ));
    }
    if usize::from(total) > THRESHOLD_GOVERNANCE_MAX_GUARDIANS {
        return Err(CryptoError::InvalidThresholdParameters(
            "total participants exceeds maximum",
        ));
    }

    let mut coeffs = Zeroizing::new(Vec::with_capacity(usize::from(threshold)));
    for _ in 0..threshold {
        coeffs.push(random_nonzero_scalar());
    }

    let mut commitments = Vec::with_capacity(usize::from(threshold));
    for coeff in coeffs.iter() {
        commitments.push(EdwardsPoint::mul_base(coeff).compress().to_bytes());
    }
    let group_verifying_key = commitments[0];
    validate_ed25519_verifying_key(&group_verifying_key)?;

    let mut shares = Vec::with_capacity(usize::from(total));
    for idx in 1..=total {
        let x = Scalar::from(idx);
        let mut eval = Zeroizing::new(Scalar::ZERO);
        for coeff in coeffs.iter().rev() {
            *eval = *eval * x + coeff;
        }
        let secret_share = eval.to_bytes();
        let public_share = EdwardsPoint::mul_base(&eval).compress().to_bytes();
        frost_verify_vss_share(idx, &public_share, &commitments)?;
        shares.push(FrostParticipantShare {
            index: idx,
            secret_share,
            public_share,
        });
    }

    Ok(FrostKeyPackage {
        threshold,
        total,
        group_verifying_key,
        commitments,
        shares,
    })
}

pub fn frost_verify_vss_share(
    index: u16,
    public_share: &[u8; 32],
    commitments: &[[u8; 32]],
) -> Result<(), CryptoError> {
    if index == 0 {
        return Err(CryptoError::InvalidThresholdParticipant(index));
    }
    if commitments.is_empty() {
        return Err(CryptoError::InvalidThresholdParameters(
            "Feldman commitments must not be empty",
        ));
    }
    let y_i = decode_torsion_free_point(public_share)?;
    let x = Scalar::from(index);
    let mut x_pow = Scalar::ONE;
    let mut expected = EdwardsPoint::default();
    for commitment in commitments {
        let c_k = decode_torsion_free_point(commitment)?;
        expected += c_k * x_pow;
        x_pow *= x;
    }
    if y_i != expected {
        return Err(CryptoError::ThresholdShareVerificationFailed(index));
    }
    Ok(())
}

pub fn frost_commit(index: u16) -> Result<(FrostSigningNonces, FrostNonceCommitment), CryptoError> {
    if index == 0 {
        return Err(CryptoError::InvalidThresholdParticipant(index));
    }
    let mut d = random_nonzero_scalar();
    let mut e = random_nonzero_scalar();
    let hiding = EdwardsPoint::mul_base(&d).compress().to_bytes();
    let binding = EdwardsPoint::mul_base(&e).compress().to_bytes();
    let d_bytes = d.to_bytes();
    let e_bytes = e.to_bytes();
    d.zeroize();
    e.zeroize();

    Ok((
        FrostSigningNonces {
            index,
            d: d_bytes,
            e: e_bytes,
        },
        FrostNonceCommitment {
            index,
            hiding,
            binding,
        },
    ))
}

struct NormalizedCommitment {
    index: u16,
    hiding: EdwardsPoint,
    binding: EdwardsPoint,
    raw: FrostNonceCommitment,
}

fn normalize_commitments(
    commitments: &[FrostNonceCommitment],
) -> Result<Vec<NormalizedCommitment>, CryptoError> {
    if commitments.is_empty() {
        return Err(CryptoError::InvalidThresholdParameters(
            "commitments must not be empty",
        ));
    }
    let mut by_index = BTreeMap::new();
    for c in commitments {
        if c.index == 0 {
            return Err(CryptoError::InvalidThresholdParticipant(c.index));
        }
        let hiding = decode_torsion_free_point(&c.hiding)?;
        let binding = decode_torsion_free_point(&c.binding)?;
        if by_index
            .insert(
                c.index,
                NormalizedCommitment {
                    index: c.index,
                    hiding,
                    binding,
                    raw: c.clone(),
                },
            )
            .is_some()
        {
            return Err(CryptoError::InvalidThresholdParameters(
                "duplicate participant commitment index",
            ));
        }
    }
    Ok(by_index.into_values().collect())
}

fn encode_sorted_commitments(commitments: &[NormalizedCommitment]) -> Vec<u8> {
    let mut out = Vec::with_capacity(commitments.len() * 66);
    for c in commitments {
        encode_commitment(&mut out, &c.raw);
    }
    out
}

fn compute_binding_factor(
    group_verifying_key: &[u8; 32],
    message: &[u8],
    sorted_commitments_bytes: &[u8],
    commitment_count: usize,
    participant_index: u16,
) -> Scalar {
    let mut hasher = Sha512::new();
    hasher.update(FROST_ED25519_DOMAIN);
    hasher.update(b"rho\0");
    hasher.update(group_verifying_key);
    let msg_len = u32::try_from(message.len()).unwrap_or(u32::MAX);
    hasher.update(msg_len.to_le_bytes());
    hasher.update(message);
    let count = u32::try_from(commitment_count).unwrap_or(u32::MAX);
    hasher.update(count.to_le_bytes());
    hasher.update(sorted_commitments_bytes);
    hasher.update(participant_index.to_le_bytes());
    Scalar::from_hash(hasher)
}

struct GroupCommitmentContext {
    group_r: EdwardsPoint,
    challenge: Scalar,
    per_participant: BTreeMap<u16, (Scalar, EdwardsPoint)>,
}

fn compute_group_commitment_and_challenge(
    group_verifying_key: &[u8; 32],
    message: &[u8],
    sorted_commitments: &[NormalizedCommitment],
) -> Result<GroupCommitmentContext, CryptoError> {
    let sorted_bytes = encode_sorted_commitments(sorted_commitments);
    let mut group_r = EdwardsPoint::default();
    let mut per_participant = BTreeMap::new();

    for c in sorted_commitments {
        let rho_i = compute_binding_factor(
            group_verifying_key,
            message,
            &sorted_bytes,
            sorted_commitments.len(),
            c.index,
        );
        let r_i = c.hiding + (c.binding * rho_i);
        if r_i.is_small_order() || !r_i.is_torsion_free() {
            return Err(CryptoError::InvalidThresholdPoint);
        }
        group_r += r_i;
        per_participant.insert(c.index, (rho_i, r_i));
    }

    if group_r.is_small_order() || !group_r.is_torsion_free() {
        return Err(CryptoError::InvalidThresholdPoint);
    }

    let r_bytes = group_r.compress().to_bytes();
    // Standard Ed25519 challenge H(R || A || m) matching ed25519-dalek::VerifyingKey::verify_strict.
    let mut challenge_hasher = Sha512::new();
    challenge_hasher.update(r_bytes);
    challenge_hasher.update(group_verifying_key);
    challenge_hasher.update(message);
    let challenge = Scalar::from_hash(challenge_hasher);

    Ok(GroupCommitmentContext {
        group_r,
        challenge,
        per_participant,
    })
}

fn compute_lagrange_coefficient(
    participant_index: u16,
    sorted_commitments: &[NormalizedCommitment],
) -> Result<Scalar, CryptoError> {
    let x_i = Scalar::from(participant_index);
    let mut num = Scalar::ONE;
    let mut den = Scalar::ONE;

    for other in sorted_commitments {
        if other.index == participant_index {
            continue;
        }
        let x_j = Scalar::from(other.index);
        num *= x_j;
        den *= x_j - x_i;
    }

    if den == Scalar::ZERO {
        return Err(CryptoError::InvalidThresholdParticipant(participant_index));
    }
    Ok(num * den.invert())
}

pub fn frost_sign_share(
    share: &FrostParticipantShare,
    nonces: FrostSigningNonces,
    group_verifying_key: &[u8; 32],
    message: &[u8],
    commitments: &[FrostNonceCommitment],
) -> Result<FrostSignatureShare, CryptoError> {
    if share.index == 0 || share.index != nonces.index {
        return Err(CryptoError::InvalidThresholdParticipant(share.index));
    }
    validate_ed25519_verifying_key(group_verifying_key)?;
    let sorted = normalize_commitments(commitments)?;
    let own_commitment = sorted
        .iter()
        .find(|c| c.index == share.index)
        .ok_or(CryptoError::InvalidThresholdParticipant(share.index))?;
    let s_i = Zeroizing::new(decode_canonical_scalar(&share.secret_share)?);
    if EdwardsPoint::mul_base(&s_i).compress().to_bytes() != share.public_share {
        return Err(CryptoError::InvalidThresholdPoint);
    }
    let d_i = Zeroizing::new(decode_canonical_scalar(&nonces.d)?);
    let e_i = Zeroizing::new(decode_canonical_scalar(&nonces.e)?);
    if EdwardsPoint::mul_base(&d_i).compress().to_bytes() != own_commitment.raw.hiding
        || EdwardsPoint::mul_base(&e_i).compress().to_bytes() != own_commitment.raw.binding
    {
        return Err(CryptoError::InvalidThresholdParameters(
            "signing nonces do not match participant commitment",
        ));
    }
    let ctx = compute_group_commitment_and_challenge(group_verifying_key, message, &sorted)?;
    let (rho_i, _) = ctx
        .per_participant
        .get(&share.index)
        .ok_or(CryptoError::InvalidThresholdParticipant(share.index))?;
    let lambda_i = compute_lagrange_coefficient(share.index, &sorted)?;

    let z_i = *d_i + (*e_i * rho_i) + (lambda_i * *s_i * ctx.challenge);

    Ok(FrostSignatureShare {
        index: share.index,
        z: z_i.to_bytes(),
    })
}

pub fn frost_verify_share(
    index: u16,
    public_share: &[u8; 32],
    group_verifying_key: &[u8; 32],
    message: &[u8],
    commitments: &[FrostNonceCommitment],
    sig_share: &FrostSignatureShare,
) -> Result<(), CryptoError> {
    if index == 0 || sig_share.index != index {
        return Err(CryptoError::InvalidThresholdParticipant(index));
    }
    validate_ed25519_verifying_key(group_verifying_key)?;
    let y_i = decode_torsion_free_point(public_share)?;
    let z_i = decode_canonical_scalar(&sig_share.z)?;
    let sorted = normalize_commitments(commitments)?;
    let ctx = compute_group_commitment_and_challenge(group_verifying_key, message, &sorted)?;
    let (_, r_i) = ctx
        .per_participant
        .get(&index)
        .ok_or(CryptoError::InvalidThresholdParticipant(index))?;
    let lambda_i = compute_lagrange_coefficient(index, &sorted)?;

    let lhs = EdwardsPoint::mul_base(&z_i);
    let rhs = r_i + (y_i * (ctx.challenge * lambda_i));
    if lhs != rhs {
        return Err(CryptoError::ThresholdShareVerificationFailed(index));
    }
    Ok(())
}

pub fn frost_aggregate(
    threshold: u16,
    group_verifying_key: &[u8; 32],
    message: &[u8],
    commitments: &[FrostNonceCommitment],
    shares: &[FrostSignatureShare],
    public_shares: Option<&[(u16, [u8; 32])]>,
) -> Result<[u8; THRESHOLD_GOVERNANCE_SIGNATURE_BYTES], CryptoError> {
    if threshold == 0 {
        return Err(CryptoError::InvalidThresholdParameters(
            "threshold must be >= 1",
        ));
    }
    if shares.len() < usize::from(threshold) {
        return Err(CryptoError::InsufficientThresholdShares {
            actual: shares.len(),
            required: usize::from(threshold),
        });
    }

    validate_ed25519_verifying_key(group_verifying_key)?;
    let sorted_commitments = normalize_commitments(commitments)?;
    if sorted_commitments.len() != shares.len() {
        return Err(CryptoError::InvalidThresholdParameters(
            "commitment count must match share count",
        ));
    }

    let mut shares_by_index = BTreeMap::new();
    for share in shares {
        if share.index == 0 {
            return Err(CryptoError::InvalidThresholdParticipant(share.index));
        }
        let z_i = decode_canonical_scalar(&share.z)?;
        if shares_by_index.insert(share.index, (share, z_i)).is_some() {
            return Err(CryptoError::InvalidThresholdParameters(
                "duplicate signature share for participant",
            ));
        }
    }

    for commitment in &sorted_commitments {
        if !shares_by_index.contains_key(&commitment.index) {
            return Err(CryptoError::InvalidThresholdParticipant(commitment.index));
        }
    }

    if let Some(public_shares) = public_shares {
        let mut pk_map = BTreeMap::new();
        for &(index, pk) in public_shares {
            if pk_map.insert(index, pk).is_some() {
                return Err(CryptoError::InvalidThresholdParameters(
                    "duplicate public share index",
                ));
            }
        }
        for (index, (sig_share, _)) in &shares_by_index {
            let public_share = pk_map
                .get(index)
                .ok_or(CryptoError::InvalidThresholdParticipant(*index))?;
            frost_verify_share(
                *index,
                public_share,
                group_verifying_key,
                message,
                commitments,
                sig_share,
            )?;
        }
    }

    let ctx =
        compute_group_commitment_and_challenge(group_verifying_key, message, &sorted_commitments)?;
    let mut z_total = Scalar::ZERO;
    for (_, (_, z_i)) in shares_by_index {
        z_total += z_i;
    }

    let mut sig_bytes = [0u8; THRESHOLD_GOVERNANCE_SIGNATURE_BYTES];
    sig_bytes[..32].copy_from_slice(&ctx.group_r.compress().to_bytes());
    sig_bytes[32..].copy_from_slice(&z_total.to_bytes());

    verify_threshold_aggregate_signature(group_verifying_key, message, &sig_bytes)?;
    Ok(sig_bytes)
}

pub fn frost_group_commitment(
    group_verifying_key: &[u8; 32],
    message: &[u8],
    commitments: &[FrostNonceCommitment],
) -> Result<[u8; 32], CryptoError> {
    validate_ed25519_verifying_key(group_verifying_key)?;
    let sorted = normalize_commitments(commitments)?;
    let ctx = compute_group_commitment_and_challenge(group_verifying_key, message, &sorted)?;
    Ok(ctx.group_r.compress().to_bytes())
}

pub fn verify_threshold_aggregate_signature(
    group_verifying_key: &[u8],
    message: &[u8],
    aggregate_signature: &[u8],
) -> Result<(), CryptoError> {
    let vk_bytes = validate_ed25519_verifying_key(group_verifying_key)
        .map_err(|_| CryptoError::ThresholdAggregateVerificationFailed)?;
    let vk = VerifyingKey::from_bytes(&vk_bytes)
        .map_err(|_| CryptoError::ThresholdAggregateVerificationFailed)?;
    if vk.is_weak() {
        return Err(CryptoError::ThresholdAggregateVerificationFailed);
    }
    let sig_bytes: [u8; THRESHOLD_GOVERNANCE_SIGNATURE_BYTES] = aggregate_signature
        .try_into()
        .map_err(|_| CryptoError::ThresholdAggregateVerificationFailed)?;
    let signature = Signature::from_bytes(&sig_bytes);
    vk.verify_strict(message, &signature)
        .map_err(|_| CryptoError::ThresholdAggregateVerificationFailed)
}

pub fn threshold_governance_proposal_signing_bytes(
    workspace_id: &WorkspaceId,
    proposal_id: &str,
    governance_epoch: u64,
    action: &ThresholdGovernanceAction,
) -> Vec<u8> {
    let epoch_bytes = governance_epoch.to_le_bytes();
    match action {
        ThresholdGovernanceAction::TransferRootOwnership {
            new_owner_device_id,
        } => encode_length_prefixed_aad(
            THRESHOLD_GOVERNANCE_DOMAIN,
            &[
                workspace_id.0.as_bytes(),
                proposal_id.as_bytes(),
                &epoch_bytes,
                &[0x01],
                new_owner_device_id.0.as_bytes(),
            ],
        ),
        ThresholdGovernanceAction::EmergencyGuardianRecovery {
            target_device_id,
            recovery_public_key,
        } => encode_length_prefixed_aad(
            THRESHOLD_GOVERNANCE_DOMAIN,
            &[
                workspace_id.0.as_bytes(),
                proposal_id.as_bytes(),
                &epoch_bytes,
                &[0x02],
                target_device_id.0.as_bytes(),
                recovery_public_key.as_slice(),
            ],
        ),
    }
}

pub fn threshold_governance_proposal_digest(
    workspace_id: &WorkspaceId,
    proposal_id: &str,
    governance_epoch: u64,
    action: &ThresholdGovernanceAction,
) -> [u8; 32] {
    let bytes = threshold_governance_proposal_signing_bytes(
        workspace_id,
        proposal_id,
        governance_epoch,
        action,
    );
    let mut hasher = Sha512::new();
    hasher.update(FROST_ED25519_DOMAIN);
    hasher.update(b"proposal-digest\0");
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest[..32]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chaft_types::DeviceId;

    fn sample_proposal_message(proposal_id: &str, epoch: u64) -> Vec<u8> {
        threshold_governance_proposal_signing_bytes(
            &WorkspaceId("wrk_frost_test".to_owned()),
            proposal_id,
            epoch,
            &ThresholdGovernanceAction::TransferRootOwnership {
                new_owner_device_id: DeviceId("dev_new_owner".to_owned()),
            },
        )
    }

    #[test]
    fn frost_keygen_and_feldman_vss_verify_all_shares() {
        let pkg = frost_keygen_dealer(3, 5).unwrap();
        assert_eq!(pkg.threshold, 3);
        assert_eq!(pkg.total, 5);
        assert_eq!(pkg.commitments.len(), 3);
        assert_eq!(pkg.shares.len(), 5);
        assert_eq!(pkg.commitments[0], pkg.group_verifying_key);

        for share in &pkg.shares {
            frost_verify_vss_share(share.index, &share.public_share, &pkg.commitments).unwrap();
        }

        // Tampered public share must fail VSS check.
        let mut bad_pub = pkg.shares[0].public_share;
        bad_pub[0] ^= 0x01;
        assert!(frost_verify_vss_share(1, &bad_pub, &pkg.commitments).is_err());
    }

    #[test]
    fn frost_any_threshold_subset_in_any_permutation_produces_strict_ed25519_sig() {
        let pkg = frost_keygen_dealer(2, 4).unwrap();
        let message = sample_proposal_message("prop_1", 1);
        let public_shares = pkg
            .shares
            .iter()
            .map(|s| (s.index, s.public_share))
            .collect::<Vec<_>>();

        // Test every 2-of-4 subset, and reverse share submission order!
        for i in 0..4 {
            for j in (i + 1)..4 {
                let (nonce_a, comm_a) = frost_commit(pkg.shares[i].index).unwrap();
                let (nonce_b, comm_b) = frost_commit(pkg.shares[j].index).unwrap();

                // Deliberately pass commitments in reverse order to test order invariance.
                let commitments_rev = vec![comm_b.clone(), comm_a.clone()];
                let share_a = frost_sign_share(
                    &pkg.shares[i],
                    nonce_a,
                    &pkg.group_verifying_key,
                    &message,
                    &commitments_rev,
                )
                .unwrap();
                let share_b = frost_sign_share(
                    &pkg.shares[j],
                    nonce_b,
                    &pkg.group_verifying_key,
                    &message,
                    &[comm_a.clone(), comm_b.clone()],
                )
                .unwrap();

                frost_verify_share(
                    pkg.shares[i].index,
                    &pkg.shares[i].public_share,
                    &pkg.group_verifying_key,
                    &message,
                    &commitments_rev,
                    &share_a,
                )
                .unwrap();

                let sig_fwd = frost_aggregate(
                    pkg.threshold,
                    &pkg.group_verifying_key,
                    &message,
                    &[comm_a.clone(), comm_b.clone()],
                    &[share_a.clone(), share_b.clone()],
                    Some(&public_shares),
                )
                .unwrap();
                let sig_rev = frost_aggregate(
                    pkg.threshold,
                    &pkg.group_verifying_key,
                    &message,
                    &commitments_rev,
                    &[share_b, share_a],
                    Some(&public_shares),
                )
                .unwrap();

                assert_eq!(sig_fwd, sig_rev);

                let vk = VerifyingKey::from_bytes(&pkg.group_verifying_key).unwrap();
                let sig = Signature::from_bytes(&sig_fwd);
                vk.verify_strict(&message, &sig).unwrap();
                verify_threshold_aggregate_signature(&pkg.group_verifying_key, &message, &sig_fwd)
                    .unwrap();
            }
        }
    }

    #[test]
    fn frost_sub_threshold_shares_cannot_aggregate_or_forge() {
        let pkg = frost_keygen_dealer(3, 5).unwrap();
        let message = sample_proposal_message("prop_2", 1);

        // Only 2 shares (< 3)
        let (n1, c1) = frost_commit(1).unwrap();
        let (n2, c2) = frost_commit(2).unwrap();
        let commitments = vec![c1, c2];
        let s1 = frost_sign_share(
            &pkg.shares[0],
            n1,
            &pkg.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();
        let s2 = frost_sign_share(
            &pkg.shares[1],
            n2,
            &pkg.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();

        // Direct aggregation with threshold=3 rejects < 3 shares.
        assert!(matches!(
            frost_aggregate(
                pkg.threshold,
                &pkg.group_verifying_key,
                &message,
                &commitments,
                &[s1.clone(), s2.clone()],
                None,
            ),
            Err(CryptoError::InsufficientThresholdShares {
                actual: 2,
                required: 3
            })
        ));

        // Even if a dishonest coordinator claims threshold=2 to bypass the count check,
        // Lagrange interpolation on 2 points does not match f(0), so verify_strict fails!
        assert!(matches!(
            frost_aggregate(
                2,
                &pkg.group_verifying_key,
                &message,
                &commitments,
                &[s1, s2],
                None,
            ),
            Err(CryptoError::ThresholdAggregateVerificationFailed)
        ));
    }

    #[test]
    fn frost_rejects_wrong_proposal_stale_epoch_and_wrong_group_key() {
        let pkg = frost_keygen_dealer(2, 3).unwrap();
        let other_pkg = frost_keygen_dealer(2, 3).unwrap();
        let message = sample_proposal_message("prop_3", 4);

        let (n1, c1) = frost_commit(1).unwrap();
        let (n2, c2) = frost_commit(2).unwrap();
        let commitments = vec![c1, c2];
        let s1 = frost_sign_share(
            &pkg.shares[0],
            n1,
            &pkg.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();
        let s2 = frost_sign_share(
            &pkg.shares[1],
            n2,
            &pkg.group_verifying_key,
            &message,
            &commitments,
        )
        .unwrap();
        let sig = frost_aggregate(
            2,
            &pkg.group_verifying_key,
            &message,
            &commitments,
            &[s1.clone(), s2],
            None,
        )
        .unwrap();

        // Wrong proposal_id
        let wrong_prop = sample_proposal_message("prop_other", 4);
        assert!(
            verify_threshold_aggregate_signature(&pkg.group_verifying_key, &wrong_prop, &sig)
                .is_err()
        );

        // Stale / wrong governance_epoch
        let stale_epoch = sample_proposal_message("prop_3", 3);
        assert!(
            verify_threshold_aggregate_signature(&pkg.group_verifying_key, &stale_epoch, &sig)
                .is_err()
        );

        // Wrong group verifying key
        assert!(
            verify_threshold_aggregate_signature(&other_pkg.group_verifying_key, &message, &sig)
                .is_err()
        );

        // Tampered share fails frost_verify_share
        let mut tampered = s1;
        tampered.z[0] ^= 0xff;
        assert!(
            frost_verify_share(
                1,
                &pkg.shares[0].public_share,
                &pkg.group_verifying_key,
                &message,
                &commitments,
                &tampered,
            )
            .is_err()
        );
    }

    #[test]
    fn frost_commitment_and_share_encoding_round_trips() {
        let pkg = frost_keygen_dealer(2, 3).unwrap();
        let msg = sample_proposal_message("prop_enc", 1);
        let (n1, c1) = frost_commit(1).unwrap();
        let (_n2, c2) = frost_commit(2).unwrap();
        let commitments = vec![c1.clone(), c2];
        let s1 = frost_sign_share(
            &pkg.shares[0],
            n1,
            &pkg.group_verifying_key,
            &msg,
            &commitments,
        )
        .unwrap();
        let payload = FrostCommitmentAndShare {
            commitment: c1,
            signature_share: s1,
            signing_commitments: commitments,
        };
        let encoded = payload.to_bytes().unwrap();
        let decoded = FrostCommitmentAndShare::from_bytes(&encoded).unwrap();
        assert_eq!(decoded, payload);
        assert!(FrostCommitmentAndShare::from_bytes(&encoded[..encoded.len() - 1]).is_err());
    }

    #[test]
    fn frost_hardening_rejects_mismatched_nonces_duplicate_shares_and_bad_points() {
        let pkg = frost_keygen_dealer(2, 3).unwrap();
        let msg = sample_proposal_message("prop_harden", 2);
        let (n1, c1) = frost_commit(1).unwrap();
        let (_n2, c2) = frost_commit(2).unwrap();
        let (n1_other, _c1_other) = frost_commit(1).unwrap();

        // Nonce from a different commitment must fail frost_sign_share.
        assert!(
            frost_sign_share(
                &pkg.shares[0],
                n1_other,
                &pkg.group_verifying_key,
                &msg,
                &[c1.clone(), c2.clone()],
            )
            .is_err()
        );

        let commitments = vec![c1.clone(), c2.clone()];
        let s1 = frost_sign_share(
            &pkg.shares[0],
            n1,
            &pkg.group_verifying_key,
            &msg,
            &commitments,
        )
        .unwrap();
        let (n2_ok, c2_ok) = frost_commit(2).unwrap();
        let commitments_ok = [c1, c2_ok];
        let (n1_ok, c1_ok) = frost_commit(1).unwrap();
        let commitments_ok2 = vec![c1_ok, c2_ok_clone(&commitments_ok[1])];
        let s1_ok = frost_sign_share(
            &pkg.shares[0],
            n1_ok,
            &pkg.group_verifying_key,
            &msg,
            &commitments_ok2,
        )
        .unwrap();
        let s2_ok = frost_sign_share(
            &pkg.shares[1],
            n2_ok,
            &pkg.group_verifying_key,
            &msg,
            &commitments_ok2,
        )
        .unwrap();

        // Duplicate public share indices in frost_aggregate must fail.
        let dup_public_shares = [
            (pkg.shares[0].index, pkg.shares[0].public_share),
            (pkg.shares[0].index, pkg.shares[1].public_share),
        ];
        assert!(
            frost_aggregate(
                2,
                &pkg.group_verifying_key,
                &msg,
                &commitments_ok2,
                &[s1_ok, s2_ok],
                Some(&dup_public_shares),
            )
            .is_err()
        );

        // Tampering z in FrostCommitmentAndShare::from_bytes to non-canonical scalar must fail.
        let mut payload = FrostCommitmentAndShare {
            commitment: commitments[0].clone(),
            signature_share: s1,
            signing_commitments: commitments,
        }
        .to_bytes()
        .unwrap();
        let z_offset = 8 + 66 + 2;
        payload[z_offset..z_offset + 32].copy_from_slice(&[0xff; 32]);
        assert!(FrostCommitmentAndShare::from_bytes(&payload).is_err());

        // Non-torsion-free / identity point (all zeros or small-order) must fail validation.
        let mut bad_bytes = [0u8; 32];
        bad_bytes[0] = 1; // Ed25519 identity point
        assert!(decode_torsion_free_point(&bad_bytes).is_err());
    }

    fn c2_ok_clone(c: &FrostNonceCommitment) -> FrostNonceCommitment {
        c.clone()
    }
}
