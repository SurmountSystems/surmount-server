//! Cluster node names. Wire names match Heartwood T2 (`surmount-1`, `surmount-2`).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// A two-node HA member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeName {
    #[serde(rename = "surmount-1")]
    Surmount1,
    #[serde(rename = "surmount-2")]
    Surmount2,
}

impl NodeName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
        }
    }

    /// PostgreSQL `application_name` / `synchronous_standby_names` token.
    pub const fn replication_app_name(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount_1",
            Self::Surmount2 => "surmount_2",
        }
    }

    pub const fn peer(self) -> Self {
        match self {
            Self::Surmount1 => Self::Surmount2,
            Self::Surmount2 => Self::Surmount1,
        }
    }
}

impl fmt::Display for NodeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NodeName {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "surmount-1" => Ok(Self::Surmount1),
            "surmount-2" => Ok(Self::Surmount2),
            other => Err(Error::Config(format!(
                "node name must be surmount-1 or surmount-2, got {other}"
            ))),
        }
    }
}

/// Persistent role in `state.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Primary,
    Standby,
    Fenced,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Standby => "standby",
            Self::Fenced => "fenced",
        }
    }
}
