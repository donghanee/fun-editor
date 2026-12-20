use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellSettings {
    pub keepalive_enabled: bool,
    pub keepalive_interval_secs: u32,
    pub scrollback_lines: usize,
}

impl ShellSettings {
    pub const MIN_KEEPALIVE_INTERVAL_SECS: u32 = 5;
    pub const MAX_KEEPALIVE_INTERVAL_SECS: u32 = 600;
    pub const MAX_SCROLLBACK_LINES: usize = 20_000;

    pub(in crate::fulgur::settings) fn validate(&mut self) {
        self.keepalive_interval_secs = self.keepalive_interval_secs.clamp(
            Self::MIN_KEEPALIVE_INTERVAL_SECS,
            Self::MAX_KEEPALIVE_INTERVAL_SECS,
        );
        self.scrollback_lines = self.scrollback_lines.min(Self::MAX_SCROLLBACK_LINES);
    }
}

impl Default for ShellSettings {
    fn default() -> Self {
        Self {
            keepalive_enabled: true,
            keepalive_interval_secs: 30,
            scrollback_lines: 2000,
        }
    }
}
