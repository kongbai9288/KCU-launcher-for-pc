//! Login page replacement lock.
//!
//! The built-in page is pinned by a compile-time digest. Any byte change is
//! refused unless the caller presents a proof produced with the owner key.
//! Two proof shapes are accepted so both key conventions are covered:
//!   - symmetric: HMAC-SHA512 over the page bytes, using a 32-byte owner key
//!   - asymmetric: detached Ed25519 signature over the page bytes
//!
//! Both paths are anchored to compile-time constants. A key supplied through
//! the environment is checked against the compiled fingerprint / public key;
//! an attacker cannot replace the page by inventing a key and setting an env
//! var. With the shipped placeholder constants every replacement is denied.
//! No real owner key is stored in this crate.

use crate::updater::verify::verify_detached;
use ed25519_compact::sha512;
use ed25519_compact::{KeyPair, Seed};
use serde_json::{json, Value};

pub const KCU_LOGIN_PAGE_ID: &str = "lightweight.login.page";
pub const KCU_LOGIN_PAGE_V1: &[u8] = b"KCU Launcher / login page v1\nbrand=KCU\nstages=external_browser,embedded_browser,pair_code\nlock=owner_key_required\n";
pub const KCU_LOGIN_DIGEST_V1: &str =
    "0fe5fd97bcb02ec88d15dcc88a4743533c5ac9df8538efe2765e8679387df765";
pub const KCU_LOGIN_KEY_ENV: &str = "KCU_LOGIN_KEY";
pub const KCU_LOGIN_TAG_BYTES: usize = 32;
pub const KCU_LOGIN_KEY_BYTES: usize = 32;
pub const KCU_LOGIN_MAX_PAGE_BYTES: usize = 1_048_576;

/// Compile-time owner anchors. Replace these two constants with the owner's
/// own values and rebuild; the shipped all-zero values are placeholders.
pub const KCU_LOGIN_TRUSTED_FINGERPRINT: [u8; 32] = [0u8; 32];
pub const KCU_LOGIN_TRUSTED_PUBLIC_KEY: [u8; 32] = [0u8; 32];

const HMAC_BLOCK: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KcuLoginDecision {
    AllowedBuiltin,
    AllowedWithKey,
    DeniedNoProof,
    DeniedKeyMismatch,
    DeniedBadTag,
    DeniedBadSignature,
    DeniedInvalidPage,
    DeniedUnconfigured,
}

impl KcuLoginDecision {
    pub fn code(&self) -> &'static str {
        match self {
            KcuLoginDecision::AllowedBuiltin => "allowed_builtin",
            KcuLoginDecision::AllowedWithKey => "allowed_with_key",
            KcuLoginDecision::DeniedNoProof => "denied_no_proof",
            KcuLoginDecision::DeniedKeyMismatch => "denied_key_mismatch",
            KcuLoginDecision::DeniedBadTag => "denied_bad_tag",
            KcuLoginDecision::DeniedBadSignature => "denied_bad_signature",
            KcuLoginDecision::DeniedInvalidPage => "denied_invalid_page",
            KcuLoginDecision::DeniedUnconfigured => "denied_unconfigured",
        }
    }

    pub fn allowed(&self) -> bool {
        matches!(self, KcuLoginDecision::AllowedBuiltin | KcuLoginDecision::AllowedWithKey)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KcuLoginProof {
    None,
    Symmetric { key_hex: String, tag_hex: String },
    Asymmetric { public_key_hex: String, signature_hex: String },
}

pub fn kcu_login_sha512_32(bytes: &[u8]) -> [u8; 32] {
    let d = sha512::Hash::hash(bytes);
    let mut out = [0u8; 32];
    out.copy_from_slice(&d[..32]);
    out
}

pub fn kcu_login_digest(bytes: &[u8]) -> String {
    hex::encode(kcu_login_sha512_32(bytes))
}

/// Fingerprint of an owner key. The owner computes this once, stores it in
/// KCU_LOGIN_TRUSTED_FINGERPRINT, and keeps the key private.
pub fn kcu_login_fingerprint(key: &[u8]) -> [u8; 32] {
    kcu_login_sha512_32(key)
}

pub fn kcu_login_hmac_tag(key: &[u8], page: &[u8]) -> String {
    hex::encode(&kcu_login_hmac(key, page)[..KCU_LOGIN_TAG_BYTES])
}

fn kcu_login_hmac(key: &[u8], msg: &[u8]) -> [u8; 64] {
    let mut block = [0u8; HMAC_BLOCK];
    if key.len() > HMAC_BLOCK {
        let d = sha512::Hash::hash(key);
        block[..64].copy_from_slice(&d);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(HMAC_BLOCK + msg.len());
    let mut outer = Vec::with_capacity(HMAC_BLOCK + 64);
    for b in block.iter() {
        inner.push(b ^ 0x36);
        outer.push(b ^ 0x5c);
    }
    inner.extend_from_slice(msg);
    let ih = sha512::Hash::hash(inner.as_slice());
    outer.extend_from_slice(&ih);
    sha512::Hash::hash(outer.as_slice())
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub fn kcu_login_signature(seed: &[u8; 32], page: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    let s = Seed::from_slice(seed).map_err(|_| "bad_seed".to_string())?;
    let kp = KeyPair::from_seed(s);
    let sig = kp.sk.sign(page, None);
    Ok((kp.pk.as_ref().to_vec(), sig.as_ref().to_vec()))
}

#[derive(Debug, Clone)]
pub struct KcuLoginGuard {
    active_digest: String,
    revision: u64,
    trusted_fingerprint: [u8; 32],
    trusted_public_key: [u8; 32],
    audit: Vec<String>,
}

impl Default for KcuLoginGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl KcuLoginGuard {
    pub fn new() -> Self {
        Self::with_trusted(KCU_LOGIN_TRUSTED_FINGERPRINT, KCU_LOGIN_TRUSTED_PUBLIC_KEY)
    }

    /// Explicit deployment configuration. The compiled defaults stay in place
    /// when this constructor is not called; env vars cannot loosen them.
    pub fn with_trusted(fingerprint: [u8; 32], public_key: [u8; 32]) -> Self {
        Self {
            active_digest: KCU_LOGIN_DIGEST_V1.to_string(),
            revision: 0,
            trusted_fingerprint: fingerprint,
            trusted_public_key: public_key,
            audit: Vec::new(),
        }
    }

    pub fn configured(&self) -> bool {
        self.trusted_fingerprint != [0u8; 32] || self.trusted_public_key != [0u8; 32]
    }

    pub fn verify_page(&self, page: &[u8], proof: &KcuLoginProof) -> KcuLoginDecision {
        if page.is_empty() || page.len() > KCU_LOGIN_MAX_PAGE_BYTES {
            return KcuLoginDecision::DeniedInvalidPage;
        }
        let digest = kcu_login_digest(page);
        if digest == self.active_digest {
            return KcuLoginDecision::AllowedBuiltin;
        }
        if !self.configured() {
            return KcuLoginDecision::DeniedUnconfigured;
        }
        match proof {
            KcuLoginProof::None => KcuLoginDecision::DeniedNoProof,
            KcuLoginProof::Symmetric { key_hex, tag_hex } => {
                let Ok(key) = hex::decode(key_hex) else {
                    return KcuLoginDecision::DeniedKeyMismatch;
                };
                if key.len() != KCU_LOGIN_KEY_BYTES {
                    return KcuLoginDecision::DeniedKeyMismatch;
                }
                let fp = kcu_login_fingerprint(&key);
                if !ct_eq(&fp, &self.trusted_fingerprint) {
                    return KcuLoginDecision::DeniedKeyMismatch;
                }
                let Ok(tag) = hex::decode(tag_hex) else {
                    return KcuLoginDecision::DeniedBadTag;
                };
                let expected = kcu_login_hmac(&key, page);
                if ct_eq(&tag, &expected[..KCU_LOGIN_TAG_BYTES]) {
                    KcuLoginDecision::AllowedWithKey
                } else {
                    KcuLoginDecision::DeniedBadTag
                }
            }
            KcuLoginProof::Asymmetric { public_key_hex, signature_hex } => {
                let Ok(pk) = hex::decode(public_key_hex) else {
                    return KcuLoginDecision::DeniedKeyMismatch;
                };
                if !ct_eq(&pk, &self.trusted_public_key) {
                    return KcuLoginDecision::DeniedKeyMismatch;
                }
                let Ok(sig) = hex::decode(signature_hex) else {
                    return KcuLoginDecision::DeniedBadSignature;
                };
                if verify_detached(&pk, page, &sig).is_ok() {
                    KcuLoginDecision::AllowedWithKey
                } else {
                    KcuLoginDecision::DeniedBadSignature
                }
            }
        }
    }

    /// Only an allowed-with-key decision mutates the active digest. Every
    /// attempt writes one code-only audit line; page bytes and keys never do.
    pub fn replace_page(&mut self, page: &[u8], proof: &KcuLoginProof) -> KcuLoginDecision {
        let d = self.verify_page(page, proof);
        if d == KcuLoginDecision::AllowedWithKey {
            self.active_digest = kcu_login_digest(page);
            self.revision += 1;
        }
        self.audit.push(format!(
            "[KCU] lightweight login-lock {} revision={} digest={}",
            d.code(),
            self.revision,
            kcu_login_digest(page)
        ));
        d
    }

    pub fn status(&self) -> Value {
        json!({
            "page_id": KCU_LOGIN_PAGE_ID,
            "locked": true,
            "owner_key_configured": self.configured(),
            "active_digest": self.active_digest,
            "revision": self.revision,
            "builtin_digest": KCU_LOGIN_DIGEST_V1,
            "key_env": KCU_LOGIN_KEY_ENV,
            "proof_shapes": ["symmetric_hmac_sha512", "asymmetric_ed25519_detached"],
            "policy": "replace_denied_without_owner_key",
        })
    }

    pub fn audit_lines(&self) -> &[String] {
        &self.audit
    }

    pub fn contract_snapshot() -> Value {
        json!({
            "page_id": KCU_LOGIN_PAGE_ID,
            "builtin_digest": KCU_LOGIN_DIGEST_V1,
            "tag_bytes": KCU_LOGIN_TAG_BYTES,
            "key_bytes": KCU_LOGIN_KEY_BYTES,
            "max_page_bytes": KCU_LOGIN_MAX_PAGE_BYTES,
            "decisions": [
                "allowed_builtin", "allowed_with_key", "denied_no_proof",
                "denied_key_mismatch", "denied_bad_tag", "denied_bad_signature",
                "denied_invalid_page", "denied_unconfigured"
            ],
            "anchors": ["KCU_LOGIN_TRUSTED_FINGERPRINT", "KCU_LOGIN_TRUSTED_PUBLIC_KEY"],
            "rule": "compile_time_anchor_no_env_override",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo_key() -> Vec<u8> {
        (0u8..32).collect::<Vec<u8>>()
    }

    fn modified() -> Vec<u8> {
        b"KCU Launcher / login page v2\nbrand=KCU\nstages=external_browser\n".to_vec()
    }

    fn symmetric_proof(key: &[u8], page: &[u8]) -> KcuLoginProof {
        KcuLoginProof::Symmetric {
            key_hex: hex::encode(key),
            tag_hex: kcu_login_hmac_tag(key, page),
        }
    }

    #[test]
    fn builtin_page_digest_is_pinned_to_an_independent_reference() {
        assert_eq!(kcu_login_digest(KCU_LOGIN_PAGE_V1), KCU_LOGIN_DIGEST_V1);
        assert_eq!(KCU_LOGIN_PAGE_V1.len(), 114);
        assert!(KCU_LOGIN_PAGE_V1.starts_with(b"KCU "));
    }

    #[test]
    fn builtin_page_loads_without_any_key() {
        let g = KcuLoginGuard::new();
        assert_eq!(g.verify_page(KCU_LOGIN_PAGE_V1, &KcuLoginProof::None), KcuLoginDecision::AllowedBuiltin);
        assert!(!g.configured());
        assert_eq!(g.status()["locked"].as_bool(), Some(true));
        assert_eq!(g.status()["revision"].as_u64(), Some(0));
    }

    #[test]
    fn default_guard_rejects_every_replacement() {
        let g = KcuLoginGuard::new();
        let page = modified();
        assert_eq!(g.verify_page(&page, &KcuLoginProof::None), KcuLoginDecision::DeniedUnconfigured);
        assert_eq!(g.verify_page(&page, &symmetric_proof(&demo_key(), &page)), KcuLoginDecision::DeniedUnconfigured);
    }

    #[test]
    fn owner_symmetric_key_allows_replacement_and_advances_revision() {
        let key = demo_key();
        let fp = kcu_login_fingerprint(&key);
        let mut g = KcuLoginGuard::with_trusted(fp, [0u8; 32]);
        let page = modified();
        assert_eq!(g.replace_page(&page, &symmetric_proof(&key, &page)), KcuLoginDecision::AllowedWithKey);
        assert_eq!(g.status()["revision"].as_u64(), Some(1));
        assert_eq!(g.status()["active_digest"].as_str(), Some(kcu_login_digest(&page).as_str()));
        assert_eq!(g.verify_page(&page, &KcuLoginProof::None), KcuLoginDecision::AllowedBuiltin);
    }

    #[test]
    fn wrong_key_or_wrong_tag_is_refused() {
        let key = demo_key();
        let fp = kcu_login_fingerprint(&key);
        let mut g = KcuLoginGuard::with_trusted(fp, [0u8; 32]);
        let page = modified();
        let mut other = demo_key();
        other[0] ^= 1;
        assert_eq!(g.verify_page(&page, &symmetric_proof(&other, &page)), KcuLoginDecision::DeniedKeyMismatch);
        let mut bad = symmetric_proof(&key, &page);
        if let KcuLoginProof::Symmetric { tag_hex, .. } = &mut bad {
            let repl = if tag_hex.starts_with('0') { "1" } else { "0" };
            tag_hex.replace_range(0..1, repl);
        }
        assert_eq!(g.verify_page(&page, &bad), KcuLoginDecision::DeniedBadTag);
        assert_eq!(g.verify_page(&page, &KcuLoginProof::None), KcuLoginDecision::DeniedNoProof);
        assert_eq!(g.status()["revision"].as_u64(), Some(0));
    }

    #[test]
    fn hmac_matches_independent_sha512_reference() {
        let key = demo_key();
        let msg = b"kcu-login-page-lock-reference";
        assert_eq!(
            kcu_login_hmac_tag(&key, msg),
            "b23c33ae8ad87816bbb416d1b54e8ff80d7af9d62bf2e95c619b7e28b91619e9"
        );
        assert_eq!(
            hex::encode(kcu_login_fingerprint(&key)),
            "3d94eea49c580aef816935762be049559d6d1440dede12e6a125f1841fff8e6f"
        );
    }

    #[test]
    fn owner_ed25519_key_allows_replacement() {
        let seed = [7u8; 32];
        let page = modified();
        let (pk, sig) = kcu_login_signature(&seed, &page).unwrap_or_default();
        assert_eq!(pk.len(), 32);
        assert_eq!(sig.len(), 64);
        let mut trusted = [0u8; 32];
        trusted.copy_from_slice(&pk);
        let mut g = KcuLoginGuard::with_trusted([0u8; 32], trusted);
        let proof = KcuLoginProof::Asymmetric {
            public_key_hex: hex::encode(&pk),
            signature_hex: hex::encode(&sig),
        };
        assert_eq!(g.replace_page(&page, &proof), KcuLoginDecision::AllowedWithKey);
        let mut tampered = page.clone();
        tampered.push(b'x');
        assert_eq!(g.verify_page(&tampered, &proof), KcuLoginDecision::DeniedBadSignature);
    }

    #[test]
    fn asymmetric_path_rejects_a_foreign_public_key() {
        let seed = [7u8; 32];
        let page = modified();
        let (pk, sig) = kcu_login_signature(&seed, &page).unwrap_or_default();
        let mut trusted = [0u8; 32];
        trusted.copy_from_slice(&pk);
        let g = KcuLoginGuard::with_trusted([0u8; 32], trusted);
        let (foreign_pk, _) = kcu_login_signature(&[9u8; 32], &page).unwrap_or_default();
        let proof = KcuLoginProof::Asymmetric {
            public_key_hex: hex::encode(&foreign_pk),
            signature_hex: hex::encode(&sig),
        };
        assert_eq!(g.verify_page(&page, &proof), KcuLoginDecision::DeniedKeyMismatch);
    }

    #[test]
    fn empty_or_oversized_page_is_refused_before_any_key_check() {
        let key = demo_key();
        let fp = kcu_login_fingerprint(&key);
        let g = KcuLoginGuard::with_trusted(fp, [0u8; 32]);
        assert_eq!(g.verify_page(&[], &symmetric_proof(&key, &[])), KcuLoginDecision::DeniedInvalidPage);
        let big = vec![b'x'; KCU_LOGIN_MAX_PAGE_BYTES + 1];
        assert_eq!(g.verify_page(&big, &KcuLoginProof::None), KcuLoginDecision::DeniedInvalidPage);
    }

    #[test]
    fn audit_lines_are_code_only_and_never_carry_keys_or_page_bytes() {
        let key = demo_key();
        let fp = kcu_login_fingerprint(&key);
        let mut g = KcuLoginGuard::with_trusted(fp, [0u8; 32]);
        let page = modified();
        let _ = g.replace_page(&page, &KcuLoginProof::None);
        let _ = g.replace_page(&page, &symmetric_proof(&key, &page));
        assert_eq!(g.audit_lines().len(), 2);
        for line in g.audit_lines() {
            assert!(line.starts_with("[KCU] "));
            assert!(!line.contains('\n'));
            assert!(!line.contains(&hex::encode(&key)));
            assert!(!line.contains("KCU Launcher / login page v2"));
        }
    }

    #[test]
    fn contract_snapshot_and_status_keep_the_lock_visible() {
        let s = KcuLoginGuard::contract_snapshot();
        assert_eq!(s["rule"], "compile_time_anchor_no_env_override");
        assert_eq!(s["decisions"].as_array().map(|v| v.len()), Some(8usize));
        assert_eq!(KcuLoginGuard::new().status()["policy"], "replace_denied_without_owner_key");
    }
}
