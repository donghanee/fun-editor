// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::ssh_config::SshHostConfig;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// Key names OpenSSH tries by default, in its preference order.
const DEFAULT_IDENTITY_FILES: &[&str] = &["id_ed25519", "id_ecdsa", "id_rsa"];

/// List the private key files to try for a host, in OpenSSH order.
///
/// Like OpenSSH, the default key names in `~/.ssh` are only used when `~/.ssh/config`
/// configures no `IdentityFile` for the host.
///
/// ### Arguments
/// - `host_config`: Settings from `~/.ssh/config` for the host.
/// - `alias`: Host as typed in the remote URL.
/// - `user`: Remote username, substituted for `%r` in `IdentityFile` values.
/// - `home`: Home directory holding `~/.ssh`.
///
/// ### Returns
/// - `Vec<PathBuf>`: Existing key files without duplicates.
pub(super) fn identity_files_for_host(
    host_config: &SshHostConfig,
    alias: &str,
    user: &str,
    home: &Path,
) -> Vec<PathBuf> {
    let mut candidates = host_config.identity_files(alias, user, home);
    if candidates.is_empty() {
        let ssh_dir = home.join(".ssh");
        candidates.extend(DEFAULT_IDENTITY_FILES.iter().map(|name| ssh_dir.join(name)));
    }

    let mut identity_files: Vec<PathBuf> = Vec::new();
    for candidate in candidates {
        if candidate.is_file() && !identity_files.contains(&candidate) {
            identity_files.push(candidate);
        }
    }
    identity_files
}

/// Read the SSH wire-format public key blob of a key file, as reported by ssh-agent.
///
/// ### Arguments
/// - `private_key`: Private key file; `<private_key>.pub` is read when present, otherwise
///   the public half is taken from an OpenSSH-format private key, encrypted or not.
///
/// ### Returns
/// - `Some(Vec<u8>)`: The public key blob.
/// - `None`: No readable public key could be found.
pub(super) fn public_key_blob(private_key: &Path) -> Option<Vec<u8>> {
    let mut public_key_path = private_key.as_os_str().to_owned();
    public_key_path.push(".pub");
    if let Ok(public_key) = std::fs::read_to_string(PathBuf::from(public_key_path)) {
        return ssh_key::PublicKey::from_openssh(public_key.trim())
            .ok()?
            .to_bytes()
            .ok();
    }
    let private_key = Zeroizing::new(std::fs::read_to_string(private_key).ok()?);
    ssh_key::PrivateKey::from_openssh(private_key.as_str())
        .ok()?
        .public_key()
        .to_bytes()
        .ok()
}

/// Replace a leading `~` with the home directory.
///
/// ### Arguments
/// - `raw`: Path as typed, e.g. `~/.ssh/id_work`.
/// - `home`: Home directory.
///
/// ### Returns
/// - `PathBuf`: The path with `~` expanded, or `raw` unchanged when it has no leading `~`.
#[must_use]
pub fn expand_tilde(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        return home.to_path_buf();
    }
    match raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        Some(rest) => home.join(rest),
        None => PathBuf::from(raw),
    }
}

/// Report whether a private key file is protected by a passphrase.
///
/// ### Arguments
/// - `path`: Private key file.
///
/// ### Returns
/// - `true`: The key is encrypted.
/// - `false`: The key is unencrypted, unreadable, or in an unrecognized format.
pub(super) fn private_key_is_encrypted(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .map(Zeroizing::new)
        .is_ok_and(|contents| key_text_is_encrypted(&contents))
}

/// Report whether PEM-armored private key text is protected by a passphrase.
///
/// OpenSSH-format keys record their cipher in the key body. Legacy PEM keys mark
/// encryption with a `Proc-Type: 4,ENCRYPTED` header or an `ENCRYPTED PRIVATE KEY` label.
///
/// ### Arguments
/// - `contents`: Private key file contents.
///
/// ### Returns
/// - `true`: The key is encrypted.
/// - `false`: The key is unencrypted or could not be parsed.
fn key_text_is_encrypted(contents: &str) -> bool {
    if contents.contains("BEGIN OPENSSH PRIVATE KEY") {
        return ssh_key::PrivateKey::from_openssh(contents).is_ok_and(|key| key.is_encrypted());
    }
    contents.contains("ENCRYPTED")
}

#[cfg(test)]
mod tests {
    use super::{expand_tilde, identity_files_for_host, key_text_is_encrypted, public_key_blob};
    use crate::fulgur::sync::ssh::session::ssh_config::SshHostConfig;
    use std::path::{Path, PathBuf};

    /// Generate throwaway keys in the test directory. Never use a user's identities.
    fn new_identity(dir: &Path, name: &str, passphrase: &str) -> PathBuf {
        let file = dir.join(name);
        let status = std::process::Command::new("ssh-keygen")
            .args([
                "-q", "-t", "ed25519", "-C", "fixture", "-N", passphrase, "-f",
            ])
            .arg(&file)
            .stdin(std::process::Stdio::null())
            .status()
            .expect("SSH identity tests require OpenSSH ssh-keygen");
        assert!(status.success());
        file
    }

    fn home() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Users\alice")
        } else {
            PathBuf::from("/home/alice")
        }
    }

    fn home_with_keys(keys: &[&str]) -> tempfile::TempDir {
        let home = tempfile::tempdir().expect("failed to create temp dir");
        let ssh_dir = home.path().join(".ssh");
        std::fs::create_dir(&ssh_dir).expect("failed to create .ssh");
        for key in keys {
            std::fs::write(ssh_dir.join(key), "fixture key").expect("failed to write key");
        }
        home
    }

    #[test]
    fn identity_files_for_host_falls_back_to_existing_default_keys_in_openssh_order() {
        let home = home_with_keys(&["id_rsa", "id_ed25519"]);
        let ssh_dir = home.path().join(".ssh");

        let files =
            identity_files_for_host(&SshHostConfig::default(), "server", "alice", home.path());

        assert_eq!(
            files,
            vec![ssh_dir.join("id_ed25519"), ssh_dir.join("id_rsa")]
        );
    }

    #[test]
    fn identity_files_for_host_skips_defaults_when_configured_and_deduplicates() {
        let home = home_with_keys(&["id_work", "id_ed25519"]);
        let host_config = SshHostConfig::parse(
            "Host server\n  IdentityFile ~/.ssh/id_work\n  IdentityFile ~/.ssh/id_missing\n\
             IdentityFile %d/.ssh/id_work\n",
            "server",
        );

        let files = identity_files_for_host(&host_config, "server", "alice", home.path());

        assert_eq!(files, vec![home.path().join(".ssh").join("id_work")]);
    }

    #[test]
    fn key_text_is_encrypted_detects_openssh_cipher() {
        let dir = tempfile::tempdir().unwrap();
        let encrypted = new_identity(dir.path(), "encrypted", "fixture");
        let plain = new_identity(dir.path(), "plain", "");
        assert!(super::private_key_is_encrypted(&encrypted));
        assert!(!super::private_key_is_encrypted(&plain));
    }

    #[test]
    fn key_text_is_encrypted_detects_legacy_pem_headers() {
        let legacy = "Proc-Type: 4,ENCRYPTED";
        let pkcs8 = "ENCRYPTED PRIVATE KEY";
        let plain = "RSA PRIVATE KEY";
        assert!(key_text_is_encrypted(legacy));
        assert!(key_text_is_encrypted(pkcs8));
        assert!(!key_text_is_encrypted(plain));
    }

    #[test]
    fn expand_tilde_only_rewrites_leading_tilde() {
        let home = home();
        assert_eq!(expand_tilde("~", &home), home);
        assert_eq!(expand_tilde("~/.ssh/id", &home), home.join(".ssh/id"));
        assert_eq!(expand_tilde("/etc/key~", &home), Path::new("/etc/key~"));
    }

    #[test]
    fn public_key_blob_reads_encrypted_openssh_key_without_passphrase() {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let encrypted = new_identity(dir.path(), "id_encrypted", "fixture");
        let plain = new_identity(dir.path(), "id_plain", "");
        // Exercise extraction from the private files, even when encrypted.
        std::fs::remove_file(encrypted.with_extension("pub")).unwrap();
        std::fs::remove_file(plain.with_extension("pub")).unwrap();

        let encrypted_blob = public_key_blob(&encrypted).expect("public half is readable");
        let plain_blob = public_key_blob(&plain).expect("public half is readable");

        assert_ne!(encrypted_blob, plain_blob);
        assert!(public_key_blob(&dir.path().join("missing")).is_none());
    }

    #[test]
    fn public_key_blob_prefers_pub_file() {
        let dir = tempfile::tempdir().expect("failed to create temp dir");
        let key = new_identity(dir.path(), "id_plain", "");
        let expected = public_key_blob(&key).expect("public file is readable");
        let saved = dir.path().join("saved");
        std::fs::rename(&key, &saved).unwrap();
        std::fs::write(&key, "not a key").unwrap();
        assert_eq!(public_key_blob(&key), Some(expected.clone()));
        std::fs::remove_file(key.with_extension("pub")).unwrap();
        assert!(public_key_blob(&key).is_none());
        assert_eq!(public_key_blob(&saved), Some(expected));
    }
}
