use super::keychain::{load_from_keychain, save_or_remove_to_keychain};
use crate::fulgur::sync::ssh::{auth::SshAuth, url::RemoteSpec};
use serde::{Deserialize, Serialize};
use std::path::Path;
use zeroize::Zeroizing;

#[derive(Serialize)]
struct Credential<'a> {
    host: &'a str,
    port: u16,
    user: &'a str,
    key_path: Option<&'a Path>,
    secret: &'a str,
}

pub(crate) fn forget(id: &str) -> anyhow::Result<()> {
    save_or_remove_to_keychain(&format!("ssh:{id}"), None)
}

pub(crate) fn save(id: &str, spec: &RemoteSpec, auth: &SshAuth) -> anyhow::Result<()> {
    let (key_path, secret) = match auth {
        SshAuth::Automatic => return Ok(()),
        SshAuth::Password(secret) => (None, secret.as_str()),
        SshAuth::KeyFile { path, passphrase } => (
            Some(path.as_path()),
            passphrase.as_ref().map_or("", |p| p.as_str()),
        ),
    };
    let value = Credential {
        host: &spec.host,
        port: spec.port,
        user: spec.user.as_deref().unwrap_or_default(),
        key_path,
        secret,
    };
    let json = Zeroizing::new(serde_json::to_string(&value)?);
    save_or_remove_to_keychain(&format!("ssh:{id}"), Some(&json))
}

// Owned values allow escaped characters in passphrases and file names.
#[derive(Deserialize)]
struct Stored {
    host: String,
    port: u16,
    user: String,
    key_path: Option<std::path::PathBuf>,
    secret: String,
}

pub(crate) fn load(id: &str, spec: &RemoteSpec) -> anyhow::Result<Option<SshAuth>> {
    let Some(json) = load_from_keychain(&format!("ssh:{id}"))?.map(Zeroizing::new) else {
        return Ok(None);
    };
    let Stored {
        host,
        port,
        user,
        key_path,
        secret,
    } = serde_json::from_str(&json)?;
    let secret = Zeroizing::new(secret);
    if host != spec.host || port != spec.port || spec.user.as_deref() != Some(user.as_str()) {
        return Ok(None);
    }
    Ok(Some(match key_path {
        Some(path) => SshAuth::KeyFile {
            path,
            passphrase: (!secret.is_empty()).then_some(secret),
        },
        None => SshAuth::Password(secret),
    }))
}
