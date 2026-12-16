use std::{
    fs::File as LocalFile,
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use sha2::{Digest, Sha256};
use ssh2::Session;

use super::client::{SftpConfig, SftpError, validate_sftp_config};

#[derive(Debug, Clone)]
pub struct PublishFile {
    pub local_path: PathBuf,
    pub remote_name: String,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct PublishResult {
    pub artist_folder: String,
    pub album_folder: String,
    pub album_path: String,
}

fn connect_auth(
    config: &SftpConfig,
    private_key: &str,
    public_key: &str,
    expected_host_key: &str,
) -> Result<(Session, ssh2::Sftp), SftpError> {
    let addresses = (config.host.as_str(), config.port)
        .to_socket_addrs()
        .map_err(|_| SftpError::Resolve)?;
    let mut stream: Option<TcpStream> = None;
    for address in addresses {
        if let Ok(candidate) = TcpStream::connect_timeout(&address, Duration::from_secs(6)) {
            let _ = candidate.set_read_timeout(Some(Duration::from_secs(60)));
            let _ = candidate.set_write_timeout(Some(Duration::from_secs(60)));
            stream = Some(candidate);
            break;
        }
    }
    let stream = stream.ok_or(SftpError::Connect)?;
    let mut session = Session::new().map_err(|_| SftpError::Handshake)?;
    session.set_tcp_stream(stream);
    session.set_timeout(60_000);
    session.handshake().map_err(|_| SftpError::Handshake)?;
    let (raw_key, _) = session.host_key().ok_or(SftpError::Handshake)?;
    let actual = format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(raw_key)));
    if actual != expected_host_key {
        return Err(SftpError::HostKeyMismatch {
            expected: expected_host_key.to_string(),
            actual,
        });
    }
    let authenticated = session
        .userauth_pubkey_memory(&config.username, Some(public_key), private_key, None)
        .or_else(|_| session.userauth_pubkey_memory(&config.username, None, private_key, None));
    if authenticated.is_err() || !session.authenticated() {
        return Err(SftpError::Auth);
    }
    let sftp = session.sftp().map_err(|_| SftpError::SftpUnavailable)?;
    Ok((session, sftp))
}

fn safe_component(value: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    let mut last_space = false;
    for character in value.trim().chars() {
        let mapped = if character.is_control() || matches!(character, '/' | '\\' | ':') {
            '-'
        } else if character.is_whitespace() {
            ' '
        } else {
            character
        };
        if mapped == ' ' {
            if last_space {
                continue;
            }
            last_space = true;
        } else {
            last_space = false;
        }
        cleaned.push(mapped);
        if cleaned.chars().count() >= 110 {
            break;
        }
    }
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn ensure_dir(sftp: &ssh2::Sftp, path: &Path) -> Result<(), SftpError> {
    match sftp.stat(path) {
        Ok(stat) if stat.is_dir() => Ok(()),
        Ok(_) => Err(SftpError::PublishFailed(format!(
            "{} exists but is not a directory",
            path.display()
        ))),
        Err(_) => sftp.mkdir(path, 0o755).map_err(|error| {
            SftpError::PublishFailed(format!(
                "Could not create remote directory {}: {error}",
                path.display()
            ))
        }),
    }
}

fn upload_and_verify(
    sftp: &ssh2::Sftp,
    local_path: &Path,
    remote_path: &str,
    expected_sha256: &str,
) -> Result<(), SftpError> {
    let mut local = LocalFile::open(local_path).map_err(|error| {
        SftpError::PublishFailed(format!(
            "Could not read local file {}: {error}",
            local_path.display()
        ))
    })?;
    let mut remote = sftp.create(Path::new(remote_path)).map_err(|error| {
        SftpError::PublishFailed(format!(
            "Could not create remote file {remote_path}: {error}"
        ))
    })?;
    std::io::copy(&mut local, &mut remote).map_err(|error| {
        SftpError::PublishFailed(format!("Upload of {remote_path} failed: {error}"))
    })?;
    remote.flush().map_err(|error| {
        SftpError::PublishFailed(format!("Could not flush {remote_path}: {error}"))
    })?;
    remote.close().map_err(|error| {
        SftpError::PublishFailed(format!("Could not close {remote_path}: {error}"))
    })?;

    // Read the uploaded bytes back and compare hashes. This doubles transfer
    // size during publishing but gives end-to-end integrity without a remote helper.
    let mut uploaded = sftp.open(Path::new(remote_path)).map_err(|error| {
        SftpError::PublishFailed(format!(
            "Could not reopen {remote_path} for verification: {error}"
        ))
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = uploaded.read(&mut buffer).map_err(|error| {
            SftpError::PublishFailed(format!("Could not verify {remote_path}: {error}"))
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual != expected_sha256 {
        return Err(SftpError::PublishFailed(format!(
            "Checksum mismatch for {remote_path}; the album was not published"
        )));
    }
    Ok(())
}

/// Upload every processed track into staging, verify each file by reading it
/// back, then atomically rename the complete album directory into the library.
pub fn publish_album(
    config: &SftpConfig,
    private_key: &str,
    public_key: &str,
    expected_host_key: Option<&str>,
    job_id: &str,
    artist: &str,
    album: &str,
    files: &[PublishFile],
    replace_existing: bool,
) -> Result<PublishResult, SftpError> {
    let config = validate_sftp_config(config)?;
    let expected = expected_host_key.ok_or(SftpError::HostKeyNotPinned)?;
    if files.is_empty() {
        return Err(SftpError::PublishFailed(
            "The album has no processed tracks to publish.".into(),
        ));
    }
    let job = safe_component(job_id, "job");
    let artist_folder = safe_component(artist, "Unknown Artist");
    let album_folder = safe_component(album, "Untitled Album");

    let (_session, sftp) = connect_auth(&config, private_key, public_key, expected)?;
    let library = config.library_path.trim_end_matches('/');
    let final_artist = format!("{library}/{artist_folder}");
    let final_album = format!("{final_artist}/{album_folder}");
    let existing = match sftp.stat(Path::new(&final_album)) {
        Ok(stat) if stat.is_dir() => true,
        Ok(_) => {
            return Err(SftpError::PublishFailed(format!(
                "{final_album} exists but is not a directory"
            )));
        }
        Err(_) => false,
    };
    if existing && !replace_existing {
        return Err(SftpError::AlreadyPublished);
    }

    let staging_root = format!("{}/{}", config.staging_path.trim_end_matches('/'), job);
    let staging_album = format!("{staging_root}/{album_folder}");
    ensure_dir(&sftp, Path::new(&staging_root))?;
    ensure_dir(&sftp, Path::new(&staging_album))?;

    for file in files {
        let remote = format!("{staging_album}/{}", file.remote_name);
        upload_and_verify(&sftp, &file.local_path, &remote, &file.sha256)?;
    }

    ensure_dir(&sftp, Path::new(&final_artist))?;
    if existing {
        // The old album stays in place until the full replacement is uploaded
        // and checksum-verified in staging. Then the swap uses only renames,
        // with a rollback if the second rename fails, so Navidrome never sees
        // a merged half-old/half-new album.
        let backup_album = format!("{final_artist}/.{album_folder}.shhhhify-backup-{job}");
        if sftp.stat(Path::new(&backup_album)).is_ok() {
            let _ = remove_tree(&sftp, Path::new(&backup_album));
        }
        sftp.rename(
            Path::new(&final_album),
            Path::new(&backup_album),
            None,
        )
        .map_err(|error| {
            SftpError::PublishFailed(format!(
                "Could not move the existing album aside before replacement: {error}"
            ))
        })?;
        if let Err(error) =
            sftp.rename(Path::new(&staging_album), Path::new(&final_album), None)
        {
            let _ = sftp.rename(Path::new(&backup_album), Path::new(&final_album), None);
            return Err(SftpError::PublishFailed(format!(
                "Could not move the verified replacement into the music library; the existing album was kept: {error}"
            )));
        }
        // The new album is already published. A leftover backup is hidden and
        // harmless; do not turn a successful replacement into a failed job.
        let _ = remove_tree(&sftp, Path::new(&backup_album));
    } else {
        sftp.rename(Path::new(&staging_album), Path::new(&final_album), None)
            .map_err(|error| {
                SftpError::PublishFailed(format!(
                    "Could not move the verified album into the music library: {error}"
                ))
            })?;
    }
    let _ = sftp.rmdir(Path::new(&staging_root));

    Ok(PublishResult {
        artist_folder,
        album_folder,
        album_path: final_album,
    })
}

fn is_dot_entry(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".") | Some("..")
    )
}

fn remove_tree(sftp: &ssh2::Sftp, path: &Path) -> Result<(), SftpError> {
    let entries = sftp.readdir(path).map_err(|error| {
        SftpError::PublishFailed(format!("Could not list {}: {error}", path.display()))
    })?;
    for (entry_path, stat) in entries {
        if is_dot_entry(&entry_path) {
            continue;
        }
        if stat.is_dir() {
            remove_tree(sftp, &entry_path)?;
        } else {
            sftp.unlink(&entry_path).map_err(|error| {
                SftpError::PublishFailed(format!(
                    "Could not remove file {}: {error}",
                    entry_path.display()
                ))
            })?;
        }
    }
    sftp.rmdir(path).map_err(|error| {
        SftpError::PublishFailed(format!(
            "Could not remove directory {}: {error}",
            path.display()
        ))
    })
}

/// Remove an album previously published by Shhhhify. Only the exact album
/// directory derived from the job's artist and album is touched; the artist
/// folder is removed only if it becomes empty.
pub fn remove_album(
    config: &SftpConfig,
    private_key: &str,
    public_key: &str,
    expected_host_key: Option<&str>,
    artist: &str,
    album: &str,
) -> Result<(), SftpError> {
    let config = validate_sftp_config(config)?;
    let expected = expected_host_key.ok_or(SftpError::HostKeyNotPinned)?;
    let artist_folder = safe_component(artist, "Unknown Artist");
    let album_folder = safe_component(album, "Untitled Album");
    let (_session, sftp) = connect_auth(&config, private_key, public_key, expected)?;
    let library = config.library_path.trim_end_matches('/');
    let artist_path = format!("{library}/{artist_folder}");
    let album_path = format!("{artist_path}/{album_folder}");

    match sftp.stat(Path::new(&album_path)) {
        Ok(stat) if stat.is_dir() => {
            remove_tree(&sftp, Path::new(&album_path))?;
        }
        Ok(_) => {
            return Err(SftpError::PublishFailed(format!(
                "{album_path} exists but is not a directory"
            )));
        }
        Err(_) => return Ok(()), // Already absent: idempotent success.
    }

    if let Ok(entries) = sftp.readdir(Path::new(&artist_path)) {
        let empty = entries.iter().all(|(entry, _)| is_dot_entry(entry));
        if empty {
            let _ = sftp.rmdir(Path::new(&artist_path));
        }
    }
    Ok(())
}
