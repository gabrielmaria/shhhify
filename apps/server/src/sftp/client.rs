use std::{
    io::Write,
    net::{TcpStream, ToSocketAddrs},
    path::Path,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ssh2::Session;
use thiserror::Error;
use uuid::Uuid;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const SESSION_TIMEOUT_MS: u32 = 15_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub library_path: String,
    pub staging_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SftpTestInfo {
    pub host_key_fingerprint: String,
    pub host_key_newly_pinned: bool,
    pub library_path: String,
    pub library_path_resolved: String,
    pub staging_path: String,
    pub staging_path_resolved: String,
    pub library_entries: usize,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SftpError {
    #[error("invalid SFTP configuration: {0}")]
    InvalidConfig(String),
    #[error("the SFTP host could not be resolved")]
    Resolve,
    #[error("the SFTP server could not be reached")]
    Connect,
    #[error("the SSH handshake failed")]
    Handshake,
    #[error("the SSH host key is not the one previously trusted")]
    HostKeyMismatch { expected: String, actual: String },
    #[error("the SSH host key has not been verified yet")]
    HostKeyNotPinned,
    #[error("this album already exists in the music library")]
    AlreadyPublished,
    #[error("publishing failed: {0}")]
    PublishFailed(String),
    #[error("the SFTP server rejected the key")]
    Auth,
    #[error("the SFTP subsystem is not available for this account")]
    SftpUnavailable,
    #[error("the configured music directory is missing or not a directory")]
    LibraryMissing,
    #[error("the configured staging directory is missing or not a directory")]
    StagingMissing,
    #[error("the staging directory is not writable")]
    StagingNotWritable,
    #[error("the SFTP operation failed")]
    Protocol,
}

impl SftpError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidConfig(_) => "sftp_invalid_config",
            Self::Resolve => "sftp_resolve",
            Self::Connect => "sftp_unreachable",
            Self::Handshake => "sftp_handshake",
            Self::HostKeyMismatch { .. } => "sftp_host_key_changed",
            Self::HostKeyNotPinned => "sftp_host_key_missing",
            Self::AlreadyPublished => "sftp_already_published",
            Self::PublishFailed(_) => "sftp_publish_failed",
            Self::Auth => "sftp_auth",
            Self::SftpUnavailable => "sftp_unavailable",
            Self::LibraryMissing => "sftp_library_missing",
            Self::StagingMissing => "sftp_staging_missing",
            Self::StagingNotWritable => "sftp_staging_not_writable",
            Self::Protocol => "sftp_protocol",
        }
    }

    pub fn user_message(&self) -> String {
        match self {
            Self::InvalidConfig(message) => format!("Check the SFTP settings: {message}"),
            Self::Resolve => "The SFTP host name could not be resolved. Check the address and Tailscale."
                .into(),
            Self::Connect => {
                "Could not reach the SFTP server. Check the address, port, server and Tailscale."
                    .into()
            }
            Self::Handshake => "The SSH handshake with the server failed.".into(),
            Self::HostKeyMismatch { expected, actual } => format!(
                "The server's SSH host key changed. Expected {expected}, received {actual}. Refusing to connect."
            ),
            Self::HostKeyNotPinned => {
                "Test the SFTP connection in Settings before publishing an album.".into()
            }
            Self::AlreadyPublished => {
                "An album with this name already exists in the music library.".into()
            }
            Self::PublishFailed(message) => message.clone(),
            Self::Auth => {
                "The server rejected the publisher key. Check that the Shhhhify public key is installed for this account."
                    .into()
            }
            Self::SftpUnavailable => {
                "The account connected but SFTP is not available. Check the server's internal-sftp configuration."
                    .into()
            }
            Self::LibraryMissing => {
                "The configured music directory does not exist inside the SFTP account's view."
                    .into()
            }
            Self::StagingMissing => {
                "The configured staging directory does not exist inside the SFTP account's view."
                    .into()
            }
            Self::StagingNotWritable => {
                "The SFTP account can see the staging directory but cannot write to it.".into()
            }
            Self::Protocol => "The SFTP server returned an unexpected response.".into(),
        }
    }
}

fn clean_host(input: &str) -> Result<String, SftpError> {
    let host = input.trim();
    if host.is_empty() || host.len() > 255 {
        return Err(SftpError::InvalidConfig(
            "enter the server host name or IP.".into(),
        ));
    }
    let valid = host.chars().all(|character| {
        character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | ':' | '%')
    });
    if !valid || host.starts_with('-') {
        return Err(SftpError::InvalidConfig(
            "the host must be a host name or IP address, without a scheme or path.".into(),
        ));
    }
    Ok(host.to_ascii_lowercase())
}

fn clean_username(input: &str) -> Result<String, SftpError> {
    let username = input.trim();
    let valid = !username.is_empty()
        && username.len() <= 64
        && username.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
        && !username.starts_with('-');
    if !valid {
        return Err(SftpError::InvalidConfig(
            "the SFTP username contains unsupported characters.".into(),
        ));
    }
    Ok(username.to_string())
}

/// Normalise an SFTP-visible absolute path such as `/Music`.
pub fn normalize_sftp_path(input: &str, label: &str) -> Result<String, SftpError> {
    let raw = input.trim();
    if raw.is_empty() || !raw.starts_with('/') {
        return Err(SftpError::InvalidConfig(format!(
            "{label} must be an absolute path inside the SFTP account's view."
        )));
    }
    if raw.chars().any(char::is_control) {
        return Err(SftpError::InvalidConfig(format!(
            "{label} contains control characters."
        )));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                return Err(SftpError::InvalidConfig(format!(
                    "{label} must not contain '..'."
                )));
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        Ok("/".into())
    } else {
        Ok(format!("/{}", parts.join("/")))
    }
}

fn is_within(child: &str, parent: &str) -> bool {
    if parent == "/" {
        return child.starts_with('/');
    }
    child == parent
        || child
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub fn validate_sftp_config(config: &SftpConfig) -> Result<SftpConfig, SftpError> {
    if config.port == 0 {
        return Err(SftpError::InvalidConfig(
            "the SFTP port must be between 1 and 65535.".into(),
        ));
    }
    let host = clean_host(&config.host)?;
    let username = clean_username(&config.username)?;
    let library_path = normalize_sftp_path(&config.library_path, "the music directory")?;
    let staging_path = normalize_sftp_path(&config.staging_path, "the staging directory")?;
    if is_within(&staging_path, &library_path) || is_within(&library_path, &staging_path) {
        return Err(SftpError::InvalidConfig(
            "the staging directory must be separate from the music directory so incomplete albums are never scanned."
                .into(),
        ));
    }
    Ok(SftpConfig {
        host,
        port: config.port,
        username,
        library_path,
        staging_path,
    })
}

fn host_key_fingerprint(raw_key: &[u8]) -> String {
    let digest = Sha256::digest(raw_key);
    format!("SHA256:{}", STANDARD_NO_PAD.encode(digest))
}

fn connect_stream(host: &str, port: u16) -> Result<TcpStream, SftpError> {
    let addresses = (host, port)
        .to_socket_addrs()
        .map_err(|_| SftpError::Resolve)?;
    let mut last_error = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => last_error = Some(error),
        }
    }
    if last_error.is_some() {
        Err(SftpError::Connect)
    } else {
        Err(SftpError::Resolve)
    }
}

fn probe_staging(sftp: &ssh2::Sftp, staging_path: &str) -> Result<(), SftpError> {
    let base = staging_path.trim_end_matches('/');
    let probe_dir = format!("{base}/.shhhhify-probe-{}", Uuid::new_v4().simple());
    let probe_file = format!("{probe_dir}/write-test");
    let dir_path = Path::new(&probe_dir);
    let file_path = Path::new(&probe_file);

    sftp.mkdir(dir_path, 0o700)
        .map_err(|_| SftpError::StagingNotWritable)?;

    let result = (|| -> Result<(), SftpError> {
        let mut file = sftp
            .create(file_path)
            .map_err(|_| SftpError::StagingNotWritable)?;
        file.write_all(b"shhhhify staging probe\n")
            .map_err(|_| SftpError::StagingNotWritable)?;
        file.close().map_err(|_| SftpError::StagingNotWritable)?;
        sftp.unlink(file_path)
            .map_err(|_| SftpError::StagingNotWritable)?;
        Ok(())
    })();

    // Best-effort cleanup: never leave probe files behind.
    let _ = sftp.unlink(file_path);
    let _ = sftp.rmdir(dir_path);
    result
}

/// Connect with the dedicated publisher key, verify the configured directories
/// and write a temporary probe inside staging only. The library is never written
/// by this test.
pub fn test_sftp_connection(
    config: &SftpConfig,
    private_key: &str,
    public_key: &str,
    expected_host_key: Option<&str>,
) -> Result<SftpTestInfo, SftpError> {
    let config = validate_sftp_config(config)?;
    let stream = connect_stream(&config.host, config.port)?;
    let mut session = Session::new().map_err(|_| SftpError::Handshake)?;
    session.set_tcp_stream(stream);
    session.set_timeout(SESSION_TIMEOUT_MS);
    session.handshake().map_err(|_| SftpError::Handshake)?;

    let (raw_host_key, _) = session.host_key().ok_or(SftpError::Handshake)?;
    let actual_fingerprint = host_key_fingerprint(raw_host_key);
    if let Some(expected) = expected_host_key {
        if expected != actual_fingerprint {
            return Err(SftpError::HostKeyMismatch {
                expected: expected.to_string(),
                actual: actual_fingerprint,
            });
        }
    }

    let authenticated = session
        .userauth_pubkey_memory(&config.username, Some(public_key), private_key, None)
        .or_else(|_| session.userauth_pubkey_memory(&config.username, None, private_key, None));
    if authenticated.is_err() || !session.authenticated() {
        return Err(SftpError::Auth);
    }

    let sftp = session.sftp().map_err(|_| SftpError::SftpUnavailable)?;
    let library = Path::new(&config.library_path);
    let library_stat = sftp.stat(library).map_err(|_| SftpError::LibraryMissing)?;
    if !library_stat.is_dir() {
        return Err(SftpError::LibraryMissing);
    }
    let library_resolved = sftp
        .realpath(library)
        .unwrap_or_else(|_| library.to_path_buf())
        .to_string_lossy()
        .to_string();
    let library_entries = sftp.readdir(library).map(|items| items.len()).unwrap_or(0);

    let staging = Path::new(&config.staging_path);
    let staging_stat = sftp.stat(staging).map_err(|_| SftpError::StagingMissing)?;
    if !staging_stat.is_dir() {
        return Err(SftpError::StagingMissing);
    }
    let staging_resolved = sftp
        .realpath(staging)
        .unwrap_or_else(|_| staging.to_path_buf())
        .to_string_lossy()
        .to_string();
    probe_staging(&sftp, &config.staging_path)?;

    Ok(SftpTestInfo {
        host_key_newly_pinned: expected_host_key.is_none(),
        host_key_fingerprint: actual_fingerprint,
        library_path: config.library_path,
        library_path_resolved: library_resolved,
        staging_path: config.staging_path,
        staging_path_resolved: staging_resolved,
        library_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> SftpConfig {
        SftpConfig {
            host: "casita".into(),
            port: 22,
            username: "navidrome-sftp".into(),
            library_path: "/Music".into(),
            staging_path: "/.music-incoming".into(),
        }
    }

    #[test]
    fn normalises_valid_configuration() {
        let normalised = validate_sftp_config(&SftpConfig {
            host: " Casita ".into(),
            library_path: "/Music/".into(),
            staging_path: "//.music-incoming/".into(),
            ..config()
        })
        .unwrap();
        assert_eq!(normalised.host, "casita");
        assert_eq!(normalised.library_path, "/Music");
        assert_eq!(normalised.staging_path, "/.music-incoming");
    }

    #[test]
    fn rejects_dangerous_or_overlapping_paths() {
        for staging in ["/Music/incoming", "/Music", "/"] {
            let broken = SftpConfig {
                staging_path: staging.into(),
                ..config()
            };
            assert!(
                validate_sftp_config(&broken).is_err(),
                "staging {staging} should be rejected"
            );
        }
        let traversal = SftpConfig {
            staging_path: "/../etc".into(),
            ..config()
        };
        assert!(validate_sftp_config(&traversal).is_err());
        let bad_host = SftpConfig {
            host: "ssh://casita".into(),
            ..config()
        };
        assert!(validate_sftp_config(&bad_host).is_err());
        let zero_port = SftpConfig {
            port: 0,
            ..config()
        };
        assert!(validate_sftp_config(&zero_port).is_err());
    }
}
