use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppEdition {
    Classic,
    Lite,
}

impl AppEdition {
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Classic => "ProxySwitch",
            Self::Lite => "ProxySwitch-Lite",
        }
    }

    pub const fn binary_stem(self) -> &'static str {
        match self {
            Self::Classic => "ProxySwitch",
            Self::Lite => "ProxySwitch-Lite",
        }
    }
}
