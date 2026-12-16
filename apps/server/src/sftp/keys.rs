use ssh_key::{Algorithm, HashAlg, LineEnding, PrivateKey, rand_core::OsRng};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KeyError {
    #[error("could not generate an Ed25519 key")]
    Generate,
    #[error("could not encode the generated key")]
    Encode,
}

#[derive(Debug, Clone)]
pub struct GeneratedKey {
    /// OpenSSH private key text. Callers must send this straight to secure
    /// storage and must never log it or return it from an HTTP handler.
    pub private_key: String,
    /// OpenSSH public key without a trailing comment.
    pub public_key: String,
    pub fingerprint: String,
}

/// Generate the dedicated Ed25519 key used only for SFTP publishing.
pub fn generate_publisher_key() -> Result<GeneratedKey, KeyError> {
    let mut rng = OsRng;
    let private =
        PrivateKey::random(&mut rng, Algorithm::Ed25519).map_err(|_| KeyError::Generate)?;
    let private_key = private
        .to_openssh(LineEnding::LF)
        .map_err(|_| KeyError::Encode)?
        .to_string();
    let public = private.public_key();
    let public_key = public.to_openssh().map_err(|_| KeyError::Encode)?;
    let fingerprint = public.fingerprint(HashAlg::Sha256).to_string();
    Ok(GeneratedKey {
        private_key,
        public_key,
        fingerprint,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_an_ed25519_openssh_key() {
        let key = generate_publisher_key().unwrap();
        assert!(
            key.private_key
                .starts_with("-----BEGIN OPENSSH PRIVATE KEY-----")
        );
        assert!(key.public_key.starts_with("ssh-ed25519 "));
        assert!(key.fingerprint.starts_with("SHA256:"));
        let other = generate_publisher_key().unwrap();
        assert_ne!(key.fingerprint, other.fingerprint);
    }
}
