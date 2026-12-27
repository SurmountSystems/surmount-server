//! 0015 fleet-probe writer. No network listener. Not the session bus server.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Spec 0015 Clause 4.17 item 1.
pub const KIND_FLEET_PROBE: &str = "fleet-probe";

/// Spec 0015 Clause 4.4 origin bound: first origin is allowed, reuse is refused.
pub const ORIGIN_BOUND: u32 = 1;

/// Spec 0015 Clause 4.9: payload length cap. Prefix is 4 bytes outside the cap.
pub const MAX_PAYLOAD: usize = 65536;

/// Spec 0015 Clause 4.17 item 6. Writer order. Do not add or drop a name.
pub const SPEC_DELTA_FIELDS: [&str; 10] = [
    "repository identifier",
    "git revision",
    "Rust toolchain version",
    "Lean toolchain version",
    "cargo audit warning count",
    "cargo audit vulnerability count",
    "cargo audit yanked count",
    "clippy pass status",
    "check pass status",
    "UTC timestamp",
];

/// Spec 0015 Clause 4.17 item 2: seq MUST increase within a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSeq {
    next: u64,
}

impl SessionSeq {
    pub fn new() -> Self {
        Self { next: 1 }
    }

    /// Next seq in this session. First encode is 1. Later encodes increase.
    pub fn next_seq(&mut self) -> u64 {
        let n = self.next;
        self.next = self.next.saturating_add(1);
        n
    }
}

impl Default for SessionSeq {
    fn default() -> Self {
        Self::new()
    }
}

/// Spec 0007 Clause 4.10 health bits recorded in the 0015 fleet-probe delta.
/// Same five names as SPEC_DELTA_FIELDS items 5 through 9. Not a second schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CiHealth {
    pub cargo_audit_warning_count: u32,
    pub cargo_audit_vulnerability_count: u32,
    pub cargo_audit_yanked_count: u32,
    pub clippy_pass: bool,
    pub check_pass: bool,
}

impl CiHealth {
    /// Parse a live local 0007 health sample. Keys are the 0015 delta names.
    pub fn from_0007_sample_text(text: &str) -> Result<Self, SampleError> {
        let mut warning = None;
        let mut vuln = None;
        let mut yanked = None;
        let mut clippy = None;
        let mut check = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                return Err(SampleError::Parse(line.to_string()));
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "cargo audit warning count" => {
                    warning = Some(parse_count(value, key)?);
                }
                "cargo audit vulnerability count" => {
                    vuln = Some(parse_count(value, key)?);
                }
                "cargo audit yanked count" => {
                    yanked = Some(parse_count(value, key)?);
                }
                "clippy pass status" => {
                    clippy = Some(parse_pass(value, key)?);
                }
                "check pass status" => {
                    check = Some(parse_pass(value, key)?);
                }
                other => return Err(SampleError::UnknownField(other.to_string())),
            }
        }
        Ok(Self {
            cargo_audit_warning_count: require_sample(warning, "cargo audit warning count")?,
            cargo_audit_vulnerability_count: require_sample(
                vuln,
                "cargo audit vulnerability count",
            )?,
            cargo_audit_yanked_count: require_sample(yanked, "cargo audit yanked count")?,
            clippy_pass: require_sample(clippy, "clippy pass status")?,
            check_pass: require_sample(check, "check pass status")?,
        })
    }
}

fn parse_count(value: &str, key: &str) -> Result<u32, SampleError> {
    value
        .parse()
        .map_err(|_| SampleError::Parse(format!("{key}: {value}")))
}

fn parse_pass(value: &str, key: &str) -> Result<bool, SampleError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(SampleError::Parse(format!("{key}: {value}"))),
    }
}

fn require_sample<T>(value: Option<T>, name: &str) -> Result<T, SampleError> {
    value.ok_or_else(|| SampleError::MissingField(name.to_string()))
}

/// Live local probe of 0007 health. Reads a sample file when present.
pub fn sample_local_ci_health() -> CiHealth {
    if let Ok(path) = std::env::var("FLEET_SCANNER_CI_HEALTH") {
        if let Ok(health) = sample_local_ci_health_from_path(Path::new(&path)) {
            return health;
        }
    }
    if let Ok(health) = sample_local_ci_health_from_path(Path::new("fleet-scanner-ci-health.txt")) {
        return health;
    }
    CiHealth {
        cargo_audit_warning_count: 0,
        cargo_audit_vulnerability_count: 0,
        cargo_audit_yanked_count: 0,
        clippy_pass: false,
        check_pass: false,
    }
}

pub fn sample_local_ci_health_from_path(path: &Path) -> Result<CiHealth, SampleError> {
    let text = std::fs::read_to_string(path).map_err(|e| SampleError::Io(e.to_string()))?;
    CiHealth::from_0007_sample_text(&text)
}

/// Local probe values. No listener, no network.
pub fn local_probe_fields() -> BTreeMap<String, DeltaValue> {
    local_probe_fields_with_health(&sample_local_ci_health())
}

/// Wire a live 0007 health sample into the ten 0015 delta names.
pub fn local_probe_fields_with_health(health: &CiHealth) -> BTreeMap<String, DeltaValue> {
    let mut fields = BTreeMap::new();
    fields.insert(
        "repository identifier".to_string(),
        DeltaValue::Text("surmount-server".to_string()),
    );
    fields.insert("git revision".to_string(), DeltaValue::Text(git_head()));
    fields.insert(
        "Rust toolchain version".to_string(),
        DeltaValue::Text("1.101.0".to_string()),
    );
    fields.insert(
        "Lean toolchain version".to_string(),
        DeltaValue::Text("absent".to_string()),
    );
    fields.insert(
        "cargo audit warning count".to_string(),
        DeltaValue::Count(health.cargo_audit_warning_count),
    );
    fields.insert(
        "cargo audit vulnerability count".to_string(),
        DeltaValue::Count(health.cargo_audit_vulnerability_count),
    );
    fields.insert(
        "cargo audit yanked count".to_string(),
        DeltaValue::Count(health.cargo_audit_yanked_count),
    );
    fields.insert(
        "clippy pass status".to_string(),
        DeltaValue::Pass(health.clippy_pass),
    );
    fields.insert(
        "check pass status".to_string(),
        DeltaValue::Pass(health.check_pass),
    );
    fields.insert(
        "UTC timestamp".to_string(),
        DeltaValue::Text(unix_utc_secs()),
    );
    fields
}

pub fn encode_fleet_probe(
    seq: u64,
    origin: u32,
    fields: &BTreeMap<String, DeltaValue>,
) -> Result<Vec<u8>, EncodeError> {
    if origin != ORIGIN_BOUND {
        return Err(EncodeError::OriginBound);
    }
    for name in fields.keys() {
        if !SPEC_DELTA_FIELDS.contains(&name.as_str()) {
            return Err(EncodeError::UnknownField(name.clone()));
        }
    }
    let mut delta = Vec::with_capacity(SPEC_DELTA_FIELDS.len());
    for name in SPEC_DELTA_FIELDS {
        let value = fields
            .get(name)
            .ok_or_else(|| EncodeError::MissingField(name.to_string()))?
            .clone();
        delta.push(NamedField {
            name: name.to_string(),
            value,
        });
    }
    let env = FleetProbeEnvelope {
        v: 1,
        kind: KIND_FLEET_PROBE.to_string(),
        seq,
        origin,
        delta,
    };
    env.to_framed()
}

pub fn decode_fleet_probe(frame: &[u8]) -> Result<FleetProbeEnvelope, DecodeError> {
    if frame.len() < 4 {
        return Err(DecodeError::ShortFrame);
    }
    let len = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    if len > MAX_PAYLOAD {
        return Err(DecodeError::LengthCap);
    }
    if frame.len() != 4 + len {
        return Err(DecodeError::LengthMismatch);
    }
    let env: FleetProbeEnvelope =
        postcard::from_bytes(&frame[4..]).map_err(|e| DecodeError::Postcard(e.to_string()))?;
    if env.v != 1 {
        return Err(DecodeError::Version);
    }
    if env.kind != KIND_FLEET_PROBE {
        return Err(DecodeError::Kind(env.kind));
    }
    Ok(env)
}

impl FleetProbeEnvelope {
    /// Frame postcard bytes. Does not enforce writer kind. Decode refuses a wrong kind.
    pub fn to_framed(&self) -> Result<Vec<u8>, EncodeError> {
        let payload =
            postcard::to_stdvec(self).map_err(|e| EncodeError::Postcard(e.to_string()))?;
        if payload.len() > MAX_PAYLOAD {
            return Err(EncodeError::PayloadTooLarge);
        }
        let len = u32::try_from(payload.len()).map_err(|_| EncodeError::PayloadTooLarge)?;
        let mut framed = Vec::with_capacity(4 + payload.len());
        framed.extend_from_slice(&len.to_be_bytes());
        framed.extend_from_slice(&payload);
        Ok(framed)
    }
}

fn git_head() -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn unix_utc_secs() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeltaValue {
    Text(String),
    Count(u32),
    Pass(bool),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedField {
    pub name: String,
    pub value: DeltaValue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetProbeEnvelope {
    pub v: u8,
    pub kind: String,
    pub seq: u64,
    pub origin: u32,
    pub delta: Vec<NamedField>,
}

impl FleetProbeEnvelope {
    pub fn delta_field_names(&self) -> Vec<&str> {
        self.delta.iter().map(|f| f.name.as_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    UnknownField(String),
    MissingField(String),
    OriginBound,
    PayloadTooLarge,
    Postcard(String),
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EncodeError::UnknownField(name) => write!(f, "unknown fleet-probe field: {name}"),
            EncodeError::MissingField(name) => write!(f, "missing fleet-probe field: {name}"),
            EncodeError::OriginBound => write!(f, "origin bound of 1 refused a further origin"),
            EncodeError::PayloadTooLarge => write!(f, "fleet-probe payload exceeds 64 KiB"),
            EncodeError::Postcard(e) => write!(f, "postcard encode: {e}"),
        }
    }
}

impl std::error::Error for EncodeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    ShortFrame,
    LengthCap,
    LengthMismatch,
    Postcard(String),
    Version,
    Kind(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::ShortFrame => write!(f, "fleet-probe frame shorter than 4 bytes"),
            DecodeError::LengthCap => write!(f, "fleet-probe length exceeds 64 KiB"),
            DecodeError::LengthMismatch => write!(f, "fleet-probe length does not match payload"),
            DecodeError::Postcard(e) => write!(f, "postcard decode: {e}"),
            DecodeError::Version => write!(f, "fleet-probe v is not 1"),
            DecodeError::Kind(kind) => write!(f, "fleet-probe kind is not fleet-probe: {kind}"),
        }
    }
}

impl std::error::Error for DecodeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleError {
    Io(String),
    Parse(String),
    MissingField(String),
    UnknownField(String),
}

impl std::fmt::Display for SampleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SampleError::Io(e) => write!(f, "0007 health sample io: {e}"),
            SampleError::Parse(e) => write!(f, "0007 health sample parse: {e}"),
            SampleError::MissingField(name) => write!(f, "0007 health sample missing {name}"),
            SampleError::UnknownField(name) => write!(f, "0007 health sample unknown {name}"),
        }
    }
}

impl std::error::Error for SampleError {}
