// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::auth::SshAuth;
use std::collections::HashMap;

/// Unique key for a (host, port, user) triple used to look up cached credentials.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SshCredKey {
    pub profile_id: Option<String>,
    pub host: String,
    pub port: u16,
    pub user: String,
}

impl SshCredKey {
    #[must_use]
    pub fn for_profile(mut self, profile: Option<&str>) -> Self {
        self.profile_id = profile.map(str::to_owned);
        self
    }

    /// Create a new credential key from its components.
    ///
    /// ### Arguments
    /// - `host`: Hostname or IP address of the remote server.
    /// - `port`: SSH port.
    /// - `user`: Username for authentication.
    pub fn new(host: impl Into<String>, port: u16, user: impl Into<String>) -> Self {
        Self {
            profile_id: None,
            host: host.into(),
            port,
            user: user.into(),
        }
    }

    /// Return a display string in `user@host:port` format.
    ///
    /// ### Returns
    /// - `String`: Human-readable representation, e.g. `"alice@example.com:22"`.
    #[must_use]
    pub fn display(&self) -> String {
        format!("{}@{}:{}", self.user, self.host, self.port)
    }
}

/// Session-scoped in-memory cache of the credentials that last authenticated each target.
///
/// Stored inside `SharedAppState` behind an `Arc<Mutex<…>>` because SSH worker threads
/// update it. Secrets are held as `Zeroizing<String>` so memory is zeroed on drop. The map
/// is never persisted to disk.
pub type SshCredentialCache = HashMap<SshCredKey, SshAuth>;
