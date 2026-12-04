use chaft_crypto::{
    ContentKey, SealedPayload, open_aes_256_gcm_siv_with_aad_zeroizing, seal_aes_256_gcm_siv,
};
use chaft_types::PayloadEncryption;
use serde_json::{Map, Value};
use zeroize::Zeroizing;

use crate::read_local_metadata_file_with_limit;
use crate::{LocalRuntime, RuntimeError, local_file_io::write_secret_bytes_exact};

pub const DESKTOP_DRAFTS_MAX_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const DRAFT_FILE: &str = "desktop-drafts.sealed";
const DRAFT_HEADER: &[u8] = b"Chaft desktop drafts\x01";
const DRAFT_KEY_CONTEXT: &str = "dev.chaft.desktop-drafts-key.v1";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

impl LocalRuntime {
    /// Opens device-local desktop drafts with the same identity used to save them.
    pub fn load_desktop_drafts(&self) -> Result<Option<Map<String, Value>>, RuntimeError> {
        let maximum = DRAFT_HEADER.len() + NONCE_LEN + TAG_LEN + DESKTOP_DRAFTS_MAX_BYTES;
        let path = self.paths.data_dir.join(DRAFT_FILE);
        let Some(bytes) = read_local_metadata_file_with_limit(&path, maximum, "desktop drafts")?
        else {
            return Ok(None);
        };
        let payload = bytes
            .strip_prefix(DRAFT_HEADER)
            .filter(|bytes| bytes.len() >= NONCE_LEN + TAG_LEN)
            .ok_or(RuntimeError::InvalidLocalSecretFile)?;
        let (nonce, ciphertext) = payload.split_at(NONCE_LEN);
        let sealed = SealedPayload {
            mode: PayloadEncryption::Aes256GcmSiv,
            key_id: DRAFT_FILE.to_owned(),
            nonce: nonce.to_vec(),
            aad: DRAFT_HEADER.to_vec(),
            bytes: ciphertext.to_vec(),
        };
        let plaintext = open_aes_256_gcm_siv_with_aad_zeroizing(
            &self.desktop_draft_key(),
            &sealed,
            DRAFT_HEADER,
        )?;
        Ok(Some(serde_json::from_slice(&plaintext)?))
    }

    /// Saves an authenticated snapshot of drafts using an owner-only atomic write.
    pub fn save_desktop_drafts(&self, json: &str) -> Result<(), RuntimeError> {
        if json.len() > DESKTOP_DRAFTS_MAX_BYTES {
            return Err(RuntimeError::MetadataFieldTooLarge {
                field: "desktop drafts",
                actual_bytes: json.len(),
                max_bytes: DESKTOP_DRAFTS_MAX_BYTES,
            });
        }
        if !serde_json::from_str::<Value>(json)?.is_object() {
            return Err(RuntimeError::InvalidLocalSecretFile);
        }
        let sealed = seal_aes_256_gcm_siv(
            DRAFT_FILE,
            &self.desktop_draft_key(),
            json.as_bytes(),
            DRAFT_HEADER,
        )?;
        let mut bytes = Vec::with_capacity(DRAFT_HEADER.len() + NONCE_LEN + sealed.bytes.len());
        bytes.extend_from_slice(DRAFT_HEADER);
        bytes.extend_from_slice(&sealed.nonce);
        bytes.extend_from_slice(&sealed.bytes);
        write_secret_bytes_exact(&self.paths.data_dir.join(DRAFT_FILE), &bytes)
    }

    fn desktop_draft_key(&self) -> ContentKey {
        let identity_secret = self.identity.signing_key_bytes_zeroizing();
        let derived = Zeroizing::new(blake3::derive_key(
            DRAFT_KEY_CONTEXT,
            identity_secret.as_ref(),
        ));
        ContentKey::from_bytes(*derived)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_survive_reopen_and_reject_a_different_identity_or_tampering() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let private_draft = "Familiar Dutch landscape";
        let drafts = serde_json::json!({"text": {"workspace::room": private_draft}});
        let first = LocalRuntime::open(dir.path(), None).unwrap();
        assert!(first.load_desktop_drafts().unwrap().is_none());
        first.save_desktop_drafts(&drafts.to_string()).unwrap();
        drop(first);

        let path = dir.path().join(DRAFT_FILE);
        let mut ciphertext = std::fs::read(&path).unwrap();
        assert!(
            !ciphertext
                .windows(private_draft.len())
                .any(|row| row == private_draft.as_bytes())
        );
        let reopened = LocalRuntime::open(dir.path(), None).unwrap();
        assert_eq!(
            reopened.load_desktop_drafts().unwrap(),
            drafts.as_object().cloned()
        );

        std::fs::copy(&path, other.path().join(DRAFT_FILE)).unwrap();
        let other_runtime = LocalRuntime::open(other.path(), None).unwrap();
        assert!(other_runtime.load_desktop_drafts().is_err());

        *ciphertext.last_mut().unwrap() ^= 1;
        std::fs::write(path, ciphertext).unwrap();
        assert!(reopened.load_desktop_drafts().is_err());
    }
}
