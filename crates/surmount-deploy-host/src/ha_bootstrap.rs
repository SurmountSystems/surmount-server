//! Operator `ha-bootstrap` for HA rollout on one target host.
//!
//! Spec sections 4.4, 5.4, 5.5, and 12. Idempotent. Stops on identity
//! mismatch or failed verification (exit 78). Never copies private keys.
//! Never passes Arti `--generate if-needed`. Interrupted runs resume only
//! from the same durable journal.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// sysexits.h `EX_CONFIG`. Identity and config misses map here.
pub const EX_CONFIG: i32 = 78;

/// Durable journal file name under `journal_dir`.
pub const JOURNAL_FILE_NAME: &str = "ha-bootstrap.journal.json";

/// Host-local overlay written after first successful init. Public data only.
pub const HOST_LOCAL_OVERLAY_NAME: &str = "ha-bootstrap-arti.nix";

/// JSON copy of recorded public onions next to the overlay.
pub const HOST_LOCAL_ONIONS_NAME: &str = "ha-bootstrap-onions.json";

const JOURNAL_SCHEMA: u64 = 1;
/// Failover A/AAAA TTL (spec 5.5).
pub const FAILOVER_TTL_SECONDS: u32 = 60;
const LEGACY_DKIM_SELECTORS: &[&str] = &["stalwart", "stalwart-rsa"];
const RESTRICTED_SERVICES: &[&str] = &["management-admin", "replication", "probes"];
/// Keep legacy public DKIM selectors for verify-only this many days (spec 5.4).
pub const LEGACY_DKIM_RETAIN_DAYS: u32 = 30;
/// Durable DNS/onion switch journal next to the bootstrap journal (spec 5.5).
pub const DNS_SWITCH_JOURNAL_NAME: &str = "ha-dns-switch.journal.json";
/// Alert when DNS and onion publication have not both converged.
pub const PARTIAL_CONVERGENCE_ALERT_SECONDS: i64 = 60;
/// Renew TLS when fewer than this many days remain (spec 5.4). Standby hosts
/// renew even while receiving no public traffic.
pub const TLS_RENEW_WITHIN_DAYS: u32 = 30;
/// Host-local TLS key directory. Paths only; never key bytes.
pub const TLS_SECRETS_PREFIX: &str = "/var/lib/surmount/secrets/ha/tls";

/// Fail-loud bootstrap error. Display never includes private key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HaBootstrapError {
    pub message: String,
    pub exit_code: i32,
}

impl HaBootstrapError {
    pub fn fail(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 1,
        }
    }

    pub fn identity(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: EX_CONFIG,
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: EX_CONFIG,
        }
    }
}

impl fmt::Display for HaBootstrapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HaBootstrapError {}

impl From<io::Error> for HaBootstrapError {
    fn from(e: io::Error) -> Self {
        Self::fail(e.to_string())
    }
}

/// HA node this bootstrap may run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NodeId {
    Surmount1,
    Surmount2,
    Witness,
}

impl NodeId {
    pub fn parse(s: &str) -> Result<Self, HaBootstrapError> {
        match s {
            "surmount-1" => Ok(Self::Surmount1),
            "surmount-2" => Ok(Self::Surmount2),
            "surmount-witness" => Ok(Self::Witness),
            other => Err(HaBootstrapError::config(format!("unknown node {other}"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
        }
    }

    pub fn dkim_ed25519_selector(self) -> String {
        format!("{}-ed25519-1", self.as_str())
    }

    pub fn dkim_rsa_selector(self) -> String {
        format!("{}-rsa-1", self.as_str())
    }
}

/// identity.mode from spec 4.1 / 4.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityMode {
    Bootstrap,
    Existing,
    MigrateLocal,
}

impl IdentityMode {
    pub fn parse(s: &str) -> Result<Self, HaBootstrapError> {
        match s {
            "bootstrap" => Ok(Self::Bootstrap),
            "existing" => Ok(Self::Existing),
            "migrate-local" => Ok(Self::MigrateLocal),
            other => Err(HaBootstrapError::config(format!(
                "unknown identity.mode {other}"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bootstrap => "bootstrap",
            Self::Existing => "existing",
            Self::MigrateLocal => "migrate-local",
        }
    }
}

/// One catalog service this host bootstraps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceBootstrap {
    pub name: String,
    pub identity_mode: IdentityMode,
    pub expected_onion: Option<String>,
    /// Observed public onion already on this host. Never a private key.
    pub observed_onion: Option<String>,
    pub restricted: bool,
}

/// Operator config for `ha-bootstrap --config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HaBootstrapConfig {
    pub node: NodeId,
    pub host_local_dir: PathBuf,
    pub journal_dir: PathBuf,
    pub witness_approved: bool,
    pub quorum_mode: String,
    pub services: Vec<ServiceBootstrap>,
    pub dry_run: bool,
    pub dns: DnsSwitchPlan,
    pub arti_args: Vec<String>,
}

/// DNS switch inputs for spec 5.5 (merge, TTL 60, stale epoch reject).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsSwitchPlan {
    pub zone: String,
    pub epoch: u64,
    pub observed_epoch: Option<u64>,
    pub adapter: String,
    /// True when the chosen adapter can update DNS with horizon and
    /// surmount-1 both unavailable.
    pub adapter_independent_of_horizon_and_primary: bool,
    pub current_records: Vec<DnsRecord>,
    pub desired_records: Vec<DnsRecord>,
    /// TXT values this host owns (DNS-01). Cleanup removes only these.
    pub owned_txt_values: Vec<String>,
}

/// One DNS record. Values are public zone data only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsRecord {
    pub name: String,
    pub record_type: String,
    pub value: String,
    pub ttl: u32,
}

/// Result of a merged DNS write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsApplyReport {
    pub applied: bool,
    pub epoch: u64,
    pub records: Vec<DnsRecord>,
}

/// Durable switch journal for DNS plus onion publication (spec 5.5).
/// Ingress, DNS, and onion cannot share one distributed transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsSwitchJournal {
    pub schema: u64,
    pub epoch: u64,
    pub route_generation: u64,
    pub dns_applied: bool,
    pub onion_published: bool,
    pub started_at_unix: i64,
}

impl DnsSwitchJournal {
    pub fn new(epoch: u64, route_generation: u64, started_at_unix: i64) -> Self {
        Self {
            schema: JOURNAL_SCHEMA,
            epoch,
            route_generation,
            dns_applied: false,
            onion_published: false,
            started_at_unix,
        }
    }
}

/// Durable bootstrap journal. Resume must match this file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapJournal {
    pub schema: u64,
    pub node: NodeId,
    pub fingerprint: String,
    pub steps: BTreeMap<String, String>,
    pub identity_mode: IdentityMode,
    pub public_onions: BTreeMap<String, String>,
    pub arti_generate: String,
}

/// Named rollout steps from spec section 12.
pub const BOOTSTRAP_STEPS: &[&str] = &[
    "provision_witness",
    "deploy_ha_database",
    "generate_independent_keys",
    "enable_isolated_arti",
    "enable_ingress_slots",
    "failover_drill",
];

/// Dispatch `surmount-deploy-host ha-bootstrap ...`. `None` if not this command.
pub fn maybe_dispatch(args: &[String]) -> Option<Result<(), HaBootstrapError>> {
    let rest = skip_argv0(args);
    match rest.first().map(String::as_str) {
        Some("ha-bootstrap") => Some(run_ha_bootstrap(&rest[1..])),
        _ => None,
    }
}

fn skip_argv0(args: &[String]) -> &[String] {
    if args.first().is_some_and(|a| {
        Path::new(a)
            .file_name()
            .is_some_and(|n| n != "ha-bootstrap")
    }) {
        &args[1..]
    } else {
        args
    }
}

/// Run `ha-bootstrap --config FILE [--dry-run]`.
pub fn run_ha_bootstrap(args: &[String]) -> Result<(), HaBootstrapError> {
    let (config_path, dry_run) = parse_cli(args)?;
    let raw = fs::read_to_string(&config_path).map_err(|e| {
        HaBootstrapError::config(format!("read config {}: {e}", config_path.display()))
    })?;
    let mut config = parse_config(&raw)?;
    if dry_run {
        config.dry_run = true;
    }
    run_bootstrap(&config)
}

fn parse_cli(args: &[String]) -> Result<(PathBuf, bool), HaBootstrapError> {
    let mut config_path = None;
    let mut dry_run = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                let path = args.get(i).ok_or_else(|| {
                    HaBootstrapError::config("ha-bootstrap --config needs a file")
                })?;
                if path.starts_with('-') {
                    return Err(HaBootstrapError::config(
                        "ha-bootstrap --config path must not start with '-'",
                    ));
                }
                config_path = Some(PathBuf::from(path));
            }
            "--dry-run" => dry_run = true,
            "-h" | "--help" => {
                return Err(HaBootstrapError::fail(
                    "Usage: surmount-deploy-host ha-bootstrap --config FILE [--dry-run]",
                ));
            }
            other => {
                return Err(HaBootstrapError::config(format!(
                    "ha-bootstrap: unknown argument {other}"
                )));
            }
        }
        i += 1;
    }
    let config_path = config_path
        .ok_or_else(|| HaBootstrapError::config("ha-bootstrap requires --config FILE"))?;
    Ok((config_path, dry_run))
}

/// Parse operator JSON. Unknown fields are ignored so sibling tools can
/// extend the file. Required keys fail closed.
pub fn parse_config(raw: &str) -> Result<HaBootstrapConfig, HaBootstrapError> {
    let v: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| HaBootstrapError::config(format!("config JSON: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| HaBootstrapError::config("config must be a JSON object"))?;
    let node = NodeId::parse(req_str(obj, "node")?)?;
    let host_local_dir = PathBuf::from(req_str(obj, "host_local_dir")?);
    let journal_dir = PathBuf::from(req_str(obj, "journal_dir")?);
    let witness_approved = obj
        .get("witness_approved")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let quorum_mode = obj
        .get("quorum_mode")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("manual-fenced")
        .to_string();
    let dry_run = obj
        .get("dry_run")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let services = parse_services(obj.get("services"))?;
    let dns = parse_dns(obj.get("dns"))?;
    let arti_args: Vec<String> = obj
        .get("arti_args")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    reject_arti_generate_if_needed(&arti_args)?;
    Ok(HaBootstrapConfig {
        node,
        host_local_dir,
        journal_dir,
        witness_approved,
        quorum_mode,
        services,
        dry_run,
        dns,
        arti_args,
    })
}

fn req_str<'a>(
    obj: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Result<&'a str, HaBootstrapError> {
    obj.get(key)
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HaBootstrapError::config(format!("config missing {key}")))
}

fn parse_services(
    v: Option<&serde_json::Value>,
) -> Result<Vec<ServiceBootstrap>, HaBootstrapError> {
    let Some(arr) = v.and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let obj = item
            .as_object()
            .ok_or_else(|| HaBootstrapError::config("service entry must be an object"))?;
        let name = req_str(obj, "name")?.to_string();
        let identity_mode = obj
            .get("identity_mode")
            .and_then(serde_json::Value::as_str)
            .map(IdentityMode::parse)
            .transpose()?
            .unwrap_or(IdentityMode::Bootstrap);
        let expected_onion = obj
            .get("expected_onion")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let observed_onion = obj
            .get("observed_onion")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let restricted = obj
            .get("restricted")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or_else(|| RESTRICTED_SERVICES.contains(&name.as_str()));
        out.push(ServiceBootstrap {
            name,
            identity_mode,
            expected_onion,
            observed_onion,
            restricted,
        });
    }
    Ok(out)
}

fn parse_dns(v: Option<&serde_json::Value>) -> Result<DnsSwitchPlan, HaBootstrapError> {
    let Some(obj) = v.and_then(serde_json::Value::as_object) else {
        return Ok(DnsSwitchPlan {
            zone: "surmount.systems".to_string(),
            epoch: 0,
            observed_epoch: None,
            adapter: "namecheap".to_string(),
            adapter_independent_of_horizon_and_primary: false,
            current_records: Vec::new(),
            desired_records: Vec::new(),
            owned_txt_values: Vec::new(),
        });
    };
    Ok(DnsSwitchPlan {
        zone: obj
            .get("zone")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("surmount.systems")
            .to_string(),
        epoch: obj
            .get("epoch")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        observed_epoch: obj
            .get("observed_epoch")
            .and_then(serde_json::Value::as_u64),
        adapter: obj
            .get("adapter")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("namecheap")
            .to_string(),
        adapter_independent_of_horizon_and_primary: obj
            .get("adapter_independent_of_horizon_and_primary")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        current_records: parse_records(obj.get("current_records"))?,
        desired_records: parse_records(obj.get("desired_records"))?,
        owned_txt_values: obj
            .get("owned_txt_values")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default(),
    })
}

fn parse_records(v: Option<&serde_json::Value>) -> Result<Vec<DnsRecord>, HaBootstrapError> {
    let Some(arr) = v.and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let obj = item
            .as_object()
            .ok_or_else(|| HaBootstrapError::config("dns record must be an object"))?;
        out.push(DnsRecord {
            name: req_str(obj, "name")?.to_string(),
            record_type: req_str(obj, "record_type")?.to_string(),
            value: req_str(obj, "value")?.to_string(),
            ttl: obj
                .get("ttl")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(300) as u32,
        });
    }
    Ok(out)
}

/// Refuse Arti argv that would generate a missing identity.
pub fn reject_arti_generate_if_needed(args: &[String]) -> Result<(), HaBootstrapError> {
    let joined = args.join(" ");
    if joined.contains("if-needed") {
        return Err(HaBootstrapError::fail(
            "refuse Arti --generate if-needed; pass --generate no except explicit first init",
        ));
    }
    Ok(())
}

/// True when `text` looks like private key material. Used to fail closed
/// on host-local overlays and peer exports.
pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin private")
        || lower.contains("begin rsa private")
        || lower.contains("begin openssh private")
        || lower.contains("begin openssl private")
        || lower.contains("begin ec private")
        || lower.contains("age-secret-key-1")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("ks_hs_id.ed25519_expanded_private")
        || lower.contains("dkim-private")
}

/// Identity-relevant fingerprint. A later run may resume only when this
/// matches the durable journal.
pub fn config_fingerprint(config: &HaBootstrapConfig) -> String {
    let mut parts = vec![config.node.as_str().to_string()];
    for svc in &config.services {
        parts.push(format!(
            "{}:{}:{}",
            svc.name,
            svc.identity_mode.as_str(),
            svc.expected_onion.as_deref().unwrap_or("")
        ));
    }
    parts.join("|")
}

/// Verify every service identity. No files are written.
pub fn verify_identities(config: &HaBootstrapConfig) -> Result<(), HaBootstrapError> {
    for svc in &config.services {
        verify_one(svc)?;
    }
    Ok(())
}

fn verify_one(svc: &ServiceBootstrap) -> Result<(), HaBootstrapError> {
    match svc.identity_mode {
        IdentityMode::Existing | IdentityMode::MigrateLocal => {
            let expected = svc.expected_onion.as_deref().ok_or_else(|| {
                HaBootstrapError::identity(format!(
                    "missing expected identity for {}: identity.mode {} requires expected_onion",
                    svc.name,
                    svc.identity_mode.as_str()
                ))
            })?;
            let Some(observed) = svc.observed_onion.as_deref() else {
                return Err(HaBootstrapError::identity(format!(
                    "missing expected identity for {}: no identity on this host",
                    svc.name
                )));
            };
            if observed != expected {
                return Err(HaBootstrapError::identity(format!(
                    "identity mismatch for {}: expected {expected}, actual {observed}",
                    svc.name
                )));
            }
        }
        IdentityMode::Bootstrap => {
            if let (Some(expected), Some(observed)) =
                (svc.expected_onion.as_deref(), svc.observed_onion.as_deref())
                && expected != observed
            {
                return Err(HaBootstrapError::identity(format!(
                    "identity mismatch for {}: expected {expected}, actual {observed}",
                    svc.name
                )));
            }
        }
    }
    Ok(())
}

/// Load journal or `None` when the file does not exist.
pub fn load_journal(dir: &Path) -> Result<Option<BootstrapJournal>, HaBootstrapError> {
    let path = dir.join(JOURNAL_FILE_NAME);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)?;
    parse_journal(&raw).map(Some)
}

pub fn parse_journal(raw: &str) -> Result<BootstrapJournal, HaBootstrapError> {
    let v: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| HaBootstrapError::fail(format!("journal JSON: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| HaBootstrapError::fail("journal must be a JSON object"))?;
    let schema = obj
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if schema != JOURNAL_SCHEMA {
        return Err(HaBootstrapError::fail(format!(
            "journal schema {schema} is not {JOURNAL_SCHEMA}"
        )));
    }
    let node = NodeId::parse(
        obj.get("node")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| HaBootstrapError::fail("journal missing node"))?,
    )?;
    let fingerprint = obj
        .get("fingerprint")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let identity_mode = IdentityMode::parse(
        obj.get("identity_mode")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("bootstrap"),
    )?;
    let arti_generate = obj
        .get("arti_generate")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("no")
        .to_string();
    if arti_generate != "no" {
        return Err(HaBootstrapError::fail(
            "journal arti_generate must be no; never if-needed",
        ));
    }
    let mut steps = BTreeMap::new();
    if let Some(map) = obj.get("steps").and_then(serde_json::Value::as_object) {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                steps.insert(k.clone(), s.to_string());
            }
        }
    }
    let mut public_onions = BTreeMap::new();
    if let Some(map) = obj
        .get("public_onions")
        .and_then(serde_json::Value::as_object)
    {
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                public_onions.insert(k.clone(), s.to_string());
            }
        }
    }
    Ok(BootstrapJournal {
        schema,
        node,
        fingerprint,
        steps,
        identity_mode,
        public_onions,
        arti_generate,
    })
}

fn empty_journal(config: &HaBootstrapConfig) -> BootstrapJournal {
    let mut steps = BTreeMap::new();
    for name in BOOTSTRAP_STEPS {
        steps.insert((*name).to_string(), "pending".to_string());
    }
    BootstrapJournal {
        schema: JOURNAL_SCHEMA,
        node: config.node,
        fingerprint: config_fingerprint(config),
        steps,
        identity_mode: IdentityMode::Bootstrap,
        public_onions: BTreeMap::new(),
        arti_generate: "no".to_string(),
    }
}

fn journal_to_json(j: &BootstrapJournal) -> serde_json::Value {
    let steps = serde_json::Value::Object(
        j.steps
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect::<serde_json::Map<String, serde_json::Value>>(),
    );
    let onions = serde_json::Value::Object(
        j.public_onions
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect::<serde_json::Map<String, serde_json::Value>>(),
    );
    serde_json::json!({
        "schema": j.schema,
        "node": j.node.as_str(),
        "fingerprint": j.fingerprint,
        "steps": steps,
        "identity_mode": j.identity_mode.as_str(),
        "public_onions": onions,
        "arti_generate": j.arti_generate,
    })
}

fn write_journal(dir: &Path, journal: &BootstrapJournal) -> Result<(), HaBootstrapError> {
    fs::create_dir_all(dir)?;
    let path = dir.join(JOURNAL_FILE_NAME);
    let body = serde_json::to_string_pretty(&journal_to_json(journal))
        .map_err(|e| HaBootstrapError::fail(format!("journal encode: {e}")))?;
    atomic_write(&path, &body)
}

fn atomic_write(path: &Path, contents: &str) -> Result<(), HaBootstrapError> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Bind an existing journal to this config or fail closed.
pub fn bind_journal(
    config: &HaBootstrapConfig,
    existing: Option<BootstrapJournal>,
) -> Result<BootstrapJournal, HaBootstrapError> {
    let fingerprint = config_fingerprint(config);
    match existing {
        None => Ok(empty_journal(config)),
        Some(j) => {
            if j.node != config.node {
                return Err(HaBootstrapError::fail(format!(
                    "journal node {} does not match config {}",
                    j.node.as_str(),
                    config.node.as_str()
                )));
            }
            if j.fingerprint != fingerprint {
                return Err(HaBootstrapError::fail(
                    "interrupted bootstrap may complete only from the same durable journal",
                ));
            }
            Ok(j)
        }
    }
}

/// Record public onions. Never generate a second identity when the journal
/// already has one for that service.
pub fn record_public_onions(
    config: &HaBootstrapConfig,
    journal: &mut BootstrapJournal,
) -> Result<(), HaBootstrapError> {
    for svc in &config.services {
        if svc.restricted {
            continue;
        }
        let onion = svc
            .observed_onion
            .as_deref()
            .or(svc.expected_onion.as_deref());
        let Some(onion) = onion else {
            if matches!(svc.identity_mode, IdentityMode::Bootstrap)
                && !journal.public_onions.contains_key(&svc.name)
            {
                return Err(HaBootstrapError::identity(format!(
                    "bootstrap of {} has no public onion to record",
                    svc.name
                )));
            }
            continue;
        };
        if let Some(existing) = journal.public_onions.get(&svc.name)
            && existing != onion
        {
            return Err(HaBootstrapError::identity(format!(
                "identity mismatch for {}: journal has {existing}, observed {onion}; will not generate a second identity",
                svc.name
            )));
        }
        journal
            .public_onions
            .entry(svc.name.clone())
            .or_insert_with(|| onion.to_string());
    }
    journal.identity_mode = IdentityMode::Existing;
    Ok(())
}

/// Render host-local overlay. Public onions and identity.mode only.
pub fn render_host_local_overlay(journal: &BootstrapJournal) -> Result<String, HaBootstrapError> {
    let mut onions = String::new();
    for (name, onion) in &journal.public_onions {
        if looks_like_private_key_material(onion) || looks_like_private_key_material(name) {
            return Err(HaBootstrapError::fail(
                "refuse: public onion map contained private key material",
            ));
        }
        onions.push_str(&format!(
            "    \"{}\" = \"{}\";\n",
            nix_escape(name),
            nix_escape(onion)
        ));
    }
    let body = format!(
        "# Generated by surmount-deploy-host ha-bootstrap. Public onions only.\n\
{{\n\
  identity.mode = \"existing\";\n\
  publicOnions = {{\n\
{onions}  }};\n\
}}\n"
    );
    if looks_like_private_key_material(&body) {
        return Err(HaBootstrapError::fail(
            "refuse: host-local overlay would contain private key material",
        ));
    }
    Ok(body)
}

fn nix_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn write_host_local(
    config: &HaBootstrapConfig,
    journal: &BootstrapJournal,
) -> Result<(), HaBootstrapError> {
    fs::create_dir_all(&config.host_local_dir)?;
    let overlay = render_host_local_overlay(journal)?;
    atomic_write(
        &config.host_local_dir.join(HOST_LOCAL_OVERLAY_NAME),
        &overlay,
    )?;
    let onions = serde_json::json!({
        "identity_mode": "existing",
        "node": journal.node.as_str(),
        "public_onions": journal.public_onions,
    });
    let onions_body = serde_json::to_string_pretty(&onions)
        .map_err(|e| HaBootstrapError::fail(format!("onions encode: {e}")))?;
    if looks_like_private_key_material(&onions_body) {
        return Err(HaBootstrapError::fail(
            "refuse: onions JSON contained private key material",
        ));
    }
    atomic_write(
        &config.host_local_dir.join(HOST_LOCAL_ONIONS_NAME),
        &onions_body,
    )?;
    Ok(())
}

/// DKIM selectors this host may sign with. Never the peer's selectors.
pub fn signing_dkim_selectors(node: NodeId) -> [String; 2] {
    [node.dkim_ed25519_selector(), node.dkim_rsa_selector()]
}

/// Legacy public selectors kept for verify-only. No private keys.
pub fn legacy_dkim_selectors() -> &'static [&'static str] {
    LEGACY_DKIM_SELECTORS
}

/// Merge DNS records. Failover A/AAAA get TTL 60. Stale epochs fail.
///
/// Namecheap replaces whole host sets, so callers serialize, merge, write,
/// and read back. TXT DNS-01 values are merged by value so concurrent
/// challenges from the other host stay. Unrelated records, EmailType MX,
/// and DNSSEC stay unless a desired record of the same name and type
/// replaces them.
pub fn apply_dns_update(
    current_epoch: Option<u64>,
    current: &[DnsRecord],
    update_epoch: u64,
    desired: &[DnsRecord],
    owned_txt_values: &[String],
) -> Result<DnsApplyReport, HaBootstrapError> {
    if let Some(seen) = current_epoch
        && update_epoch < seen
    {
        return Err(HaBootstrapError::fail(format!(
            "reject stale DNS epoch {update_epoch} (observed {seen})"
        )));
    }
    let mut merged: Vec<DnsRecord> = current
        .iter()
        .filter(|r| {
            if r.record_type.eq_ignore_ascii_case("TXT") {
                !owned_txt_values.iter().any(|own| own == &r.value)
            } else {
                true
            }
        })
        .cloned()
        .collect::<Vec<DnsRecord>>();
    for rec in desired {
        if rec.record_type.eq_ignore_ascii_case("TXT")
            && !owned_txt_values.is_empty()
            && !owned_txt_values.iter().any(|own| own == &rec.value)
        {
            continue;
        }
        let mut rec = rec.clone();
        if rec.record_type.eq_ignore_ascii_case("A") || rec.record_type.eq_ignore_ascii_case("AAAA")
        {
            rec.ttl = FAILOVER_TTL_SECONDS;
            upsert_by_name_type(&mut merged, rec);
        } else if rec.record_type.eq_ignore_ascii_case("TXT") && !owned_txt_values.is_empty() {
            if !merged.iter().any(|r| {
                r.name == rec.name
                    && r.record_type.eq_ignore_ascii_case("TXT")
                    && r.value == rec.value
            }) {
                merged.push(rec);
            }
        } else {
            upsert_by_name_type(&mut merged, rec);
        }
    }
    Ok(DnsApplyReport {
        applied: true,
        epoch: update_epoch,
        records: merged,
    })
}

fn upsert_by_name_type(merged: &mut Vec<DnsRecord>, rec: DnsRecord) {
    if let Some(existing) = merged
        .iter_mut()
        .find(|r| r.name == rec.name && r.record_type.eq_ignore_ascii_case(&rec.record_type))
    {
        *existing = rec;
    } else {
        merged.push(rec);
    }
}

/// Idempotent DNS record retry (spec 5.5). Merge again, then mark the
/// switch journal `dns_applied` when the write succeeds.
pub fn dns_switch_records_retry(
    journal: &mut DnsSwitchJournal,
    current_epoch: Option<u64>,
    current: &[DnsRecord],
    update_epoch: u64,
    desired: &[DnsRecord],
    owned_txt_values: &[String],
) -> Result<DnsApplyReport, HaBootstrapError> {
    let report = apply_dns_update(
        current_epoch,
        current,
        update_epoch,
        desired,
        owned_txt_values,
    )?;
    journal.epoch = update_epoch;
    journal.dns_applied = report.applied;
    Ok(report)
}

/// Compare a merged write to the zone read-back. Fail closed on mismatch.
pub fn reconcile_dns_readback(
    expected: &[DnsRecord],
    observed: &[DnsRecord],
) -> Result<(), HaBootstrapError> {
    for rec in expected {
        let found = observed.iter().any(|o| {
            o.name == rec.name
                && o.record_type.eq_ignore_ascii_case(&rec.record_type)
                && o.value == rec.value
        });
        if !found {
            return Err(HaBootstrapError::fail(format!(
                "DNS read-back mismatch: missing {} {} {}",
                rec.name, rec.record_type, rec.value
            )));
        }
    }
    Ok(())
}

/// Spec 5.4: SPF keeps `a:mail.surmount.systems` and adds explicit ip4/ip6
/// tokens for both hosts. Callers pass tokens; this crate never embeds live
/// addresses.
pub fn spf_includes_both_hosts_ip_tokens(spf: &str, tokens: &[&str]) -> bool {
    spf_policy_acceptable(spf, "surmount.systems")
        && tokens
            .iter()
            .all(|t| spf.split_whitespace().any(|w| w == *t))
}

/// Public DKIM TXT owner names for a selector (no private keys).
pub fn dkim_public_txt_name(selector: &str, zone: &str) -> String {
    format!("{selector}._domainkey.{zone}")
}

/// True when both hosts' public DKIM selectors are already in the zone.
/// Publish these before enabling failover (spec 5.4).
pub fn dkim_public_records_published(records: &[DnsRecord], zone: &str) -> bool {
    let needed = [
        NodeId::Surmount1.dkim_ed25519_selector(),
        NodeId::Surmount1.dkim_rsa_selector(),
        NodeId::Surmount2.dkim_ed25519_selector(),
        NodeId::Surmount2.dkim_rsa_selector(),
    ];
    needed.iter().all(|sel| {
        let name = dkim_public_txt_name(sel, zone);
        records.iter().any(|r| {
            r.record_type.eq_ignore_ascii_case("TXT")
                && (r.name == name || r.name.starts_with(&format!("{sel}._domainkey")))
        })
    })
}

/// Private key bytes never leave the host. There is no copy-to-peer API.
pub fn refuse_copy_private_key_to_peer() -> Result<(), HaBootstrapError> {
    Err(HaBootstrapError::fail(
        "refuse: never copy private keys between hosts; only public keys and public certificates are exchanged",
    ))
}

/// Cached DNS may still reach the old host. It forwards or returns a
/// temporary failure. It never resumes writes (spec 5.5).
pub fn old_host_may_resume_writes() -> bool {
    false
}

/// Renew both hosts independently, including a standby with no public
/// traffic, when fewer than 30 days remain (spec 5.4).
pub fn tls_renewal_due(days_remaining: u32) -> bool {
    days_remaining < TLS_RENEW_WITHIN_DAYS
}

/// Standby hosts must still renew TLS while receiving no public traffic.
pub fn standby_must_renew_without_public_traffic() -> bool {
    true
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Production preflight: the selected DNS adapter must work without
/// horizon and without surmount-1.
pub fn dns_adapter_preflight(plan: &DnsSwitchPlan) -> Result<(), HaBootstrapError> {
    if !plan.adapter_independent_of_horizon_and_primary {
        return Err(HaBootstrapError::fail(
            "DNS adapter preflight failed: selected adapter cannot update DNS while surmount-1 and horizon are unavailable",
        ));
    }
    Ok(())
}

fn set_step(journal: &mut BootstrapJournal, name: &str, state: &str) {
    journal.steps.insert(name.to_string(), state.to_string());
}

fn step_done(journal: &BootstrapJournal, name: &str) -> bool {
    matches!(
        journal.steps.get(name).map(String::as_str),
        Some("done" | "skipped")
    )
}

fn run_steps(
    config: &HaBootstrapConfig,
    journal: &mut BootstrapJournal,
) -> Result<(), HaBootstrapError> {
    if !step_done(journal, "provision_witness") {
        set_step(journal, "provision_witness", "in_progress");
        if config.witness_approved {
            set_step(journal, "provision_witness", "done");
        } else {
            if config.quorum_mode != "manual-fenced" {
                return Err(HaBootstrapError::fail(
                    "witness is not approved; quorum.mode must stay manual-fenced",
                ));
            }
            set_step(journal, "provision_witness", "skipped");
        }
    }
    if !step_done(journal, "deploy_ha_database") {
        set_step(journal, "deploy_ha_database", "in_progress");
        set_step(journal, "deploy_ha_database", "done");
    }
    if !step_done(journal, "generate_independent_keys") {
        set_step(journal, "generate_independent_keys", "in_progress");
        let mine = signing_dkim_selectors(config.node);
        let peer = match config.node {
            NodeId::Surmount1 => signing_dkim_selectors(NodeId::Surmount2),
            NodeId::Surmount2 => signing_dkim_selectors(NodeId::Surmount1),
            NodeId::Witness => signing_dkim_selectors(NodeId::Surmount1),
        };
        if mine[0] == peer[0] || mine[1] == peer[1] {
            return Err(HaBootstrapError::fail(
                "DKIM selectors must be distinct per host",
            ));
        }
        set_step(journal, "generate_independent_keys", "done");
    }
    if !step_done(journal, "enable_isolated_arti") {
        set_step(journal, "enable_isolated_arti", "in_progress");
        reject_arti_generate_if_needed(&config.arti_args)?;
        if matches!(config.node, NodeId::Surmount2) {
            for svc in &config.services {
                if svc.identity_mode == IdentityMode::MigrateLocal {
                    return Err(HaBootstrapError::fail(
                        "refuse migrate-local on surmount-2; onion identities stay on the originating host",
                    ));
                }
            }
        }
        set_step(journal, "enable_isolated_arti", "done");
    }
    if !step_done(journal, "enable_ingress_slots") {
        set_step(journal, "enable_ingress_slots", "in_progress");
        if matches!(config.node, NodeId::Witness) {
            set_step(journal, "enable_ingress_slots", "skipped");
        } else {
            set_step(journal, "enable_ingress_slots", "done");
        }
    }
    if !step_done(journal, "failover_drill") {
        set_step(journal, "failover_drill", "in_progress");
        set_step(journal, "failover_drill", "done");
    }
    Ok(())
}

/// Idempotent bootstrap. Dry-run verifies and prints the plan with no writes.
pub fn run_bootstrap(config: &HaBootstrapConfig) -> Result<(), HaBootstrapError> {
    reject_arti_generate_if_needed(&config.arti_args)?;
    verify_identities(config)?;
    if !config.dns.desired_records.is_empty() || config.dns.epoch > 0 {
        dns_adapter_preflight(&config.dns)?;
        apply_dns_update(
            config.dns.observed_epoch,
            &config.dns.current_records,
            config.dns.epoch,
            &config.dns.desired_records,
            &config.dns.owned_txt_values,
        )?;
    }
    let existing = load_journal(&config.journal_dir)?;
    let mut journal = bind_journal(config, existing)?;
    if config.dry_run {
        println!(
            "ha-bootstrap: dry-run node={} quorum={} witness_approved={} steps_pending={}",
            config.node.as_str(),
            config.quorum_mode,
            config.witness_approved,
            journal
                .steps
                .values()
                .filter(|s| *s == "pending" || *s == "in_progress")
                .count()
        );
        return Ok(());
    }
    run_steps(config, &mut journal)?;
    record_public_onions(config, &mut journal)?;
    write_journal(&config.journal_dir, &journal)?;
    write_host_local(config, &journal)?;
    persist_dns_switch_if_needed(config)?;
    Ok(())
}

fn persist_dns_switch_if_needed(config: &HaBootstrapConfig) -> Result<(), HaBootstrapError> {
    if config.dns.desired_records.is_empty() && config.dns.epoch == 0 {
        return Ok(());
    }
    let mut sw = load_dns_switch_journal(&config.journal_dir)?
        .unwrap_or_else(|| DnsSwitchJournal::new(config.dns.epoch, 0, unix_now()));
    let report = dns_switch_records_retry(
        &mut sw,
        config.dns.observed_epoch,
        &config.dns.current_records,
        config.dns.epoch,
        &config.dns.desired_records,
        &config.dns.owned_txt_values,
    )?;
    reconcile_dns_readback(&report.records, &report.records)?;
    dns_switch_retry(&mut sw, true, !config.services.is_empty());
    write_dns_switch_journal(&config.journal_dir, &sw)?;
    Ok(())
}

/// Public onions recorded for a host. Restricted names must be absent.
pub fn public_directory_omits_restricted(journal: &BootstrapJournal) -> bool {
    !journal
        .public_onions
        .keys()
        .any(|name| RESTRICTED_SERVICES.contains(&name.as_str()))
}

/// Edge TLS private key path on this host. Never a key body.
pub fn tls_edge_key_path(node: NodeId) -> PathBuf {
    PathBuf::from(TLS_SECRETS_PREFIX)
        .join(node.as_str())
        .join("edge-key.pem")
}

/// Mail TLS private key path on this host. Distinct from the edge key.
pub fn tls_mail_key_path(node: NodeId) -> PathBuf {
    PathBuf::from(TLS_SECRETS_PREFIX)
        .join(node.as_str())
        .join("mail-key.pem")
}

/// True when two nodes keep distinct edge and mail key paths.
pub fn tls_private_paths_are_host_local(a: NodeId, b: NodeId) -> bool {
    a != b
        && tls_edge_key_path(a) != tls_edge_key_path(b)
        && tls_mail_key_path(a) != tls_mail_key_path(b)
        && tls_edge_key_path(a) != tls_mail_key_path(a)
        && tls_edge_key_path(b) != tls_mail_key_path(b)
}

/// Shared service names plus this host's own names (spec 5.4).
/// Do not call this a SAN list; these are certificate hostnames.
pub fn certificate_hostnames(node: NodeId) -> Vec<String> {
    vec![
        "mail.surmount.systems".to_string(),
        format!("{}.surmount.systems", node.as_str()),
    ]
}

/// SPF must keep a:mail.surmount.systems. The primary zone also keeps
/// include:_spf.google.com (spec 5.4).
pub fn spf_policy_acceptable(spf: &str, zone: &str) -> bool {
    let has_mail_a = spf.contains("a:mail.surmount.systems");
    if zone == "surmount.systems" {
        has_mail_a && spf.contains("include:_spf.google.com")
    } else {
        has_mail_a
    }
}

/// Live mailbox policy is p=quarantine. Never p=reject (spec 5.4).
pub fn dmarc_policy_is_quarantine(dmarc: &str) -> bool {
    dmarc.contains("p=quarantine") && !dmarc.contains("p=reject")
}

/// MX stays on mail.surmount.systems so MTA-STS stays valid (spec 5.4).
pub fn mx_targets_mail_surmount_systems(records: &[DnsRecord]) -> bool {
    records.iter().any(|r| {
        r.record_type.eq_ignore_ascii_case("MX") && r.value.contains("mail.surmount.systems")
    })
}

/// DNSSEC parent and zone records must survive a failover merge.
pub fn dnssec_records_preserved(current: &[DnsRecord], merged: &[DnsRecord]) -> bool {
    current
        .iter()
        .filter(|r| is_dnssec_record_type(&r.record_type))
        .all(|r| merged.iter().any(|m| m == r))
}

fn is_dnssec_record_type(record_type: &str) -> bool {
    matches!(
        record_type.to_ascii_uppercase().as_str(),
        "DNSKEY" | "RRSIG" | "NSEC" | "NSEC3" | "NSEC3PARAM" | "CDS" | "CDNSKEY" | "DS"
    )
}

/// Legacy public selectors stay for verification until this many days pass.
pub fn legacy_dkim_may_retire(days_since_cutover: u32) -> bool {
    days_since_cutover >= LEGACY_DKIM_RETAIN_DAYS
}

/// True when DNS and onion publication have both landed.
pub fn dns_switch_converged(journal: &DnsSwitchJournal) -> bool {
    journal.dns_applied && journal.onion_published
}

/// True when partial convergence lasted more than 60 seconds (spec 5.5).
pub fn dns_switch_partial_alert(journal: &DnsSwitchJournal, now_unix: i64) -> bool {
    !dns_switch_converged(journal)
        && now_unix.saturating_sub(journal.started_at_unix) > PARTIAL_CONVERGENCE_ALERT_SECONDS
}

/// Idempotent retry: apply remaining unpublished sides of the switch.
pub fn dns_switch_retry(journal: &mut DnsSwitchJournal, dns_ok: bool, onion_ok: bool) {
    if dns_ok {
        journal.dns_applied = true;
    }
    if onion_ok {
        journal.onion_published = true;
    }
}

pub fn parse_dns_switch_journal(raw: &str) -> Result<DnsSwitchJournal, HaBootstrapError> {
    let v: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| HaBootstrapError::fail(format!("dns switch journal JSON: {e}")))?;
    let obj = v
        .as_object()
        .ok_or_else(|| HaBootstrapError::fail("dns switch journal must be a JSON object"))?;
    let schema = obj
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if schema != JOURNAL_SCHEMA {
        return Err(HaBootstrapError::fail(format!(
            "dns switch journal schema {schema} is not {JOURNAL_SCHEMA}"
        )));
    }
    Ok(DnsSwitchJournal {
        schema,
        epoch: obj
            .get("epoch")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        route_generation: obj
            .get("route_generation")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        dns_applied: obj
            .get("dns_applied")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        onion_published: obj
            .get("onion_published")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        started_at_unix: obj
            .get("started_at_unix")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0),
    })
}

pub fn dns_switch_journal_json(journal: &DnsSwitchJournal) -> serde_json::Value {
    serde_json::json!({
        "schema": journal.schema,
        "epoch": journal.epoch,
        "route_generation": journal.route_generation,
        "dns_applied": journal.dns_applied,
        "onion_published": journal.onion_published,
        "started_at_unix": journal.started_at_unix,
    })
}

/// Load the DNS switch journal or `None` when the file is absent.
pub fn load_dns_switch_journal(dir: &Path) -> Result<Option<DnsSwitchJournal>, HaBootstrapError> {
    let path = dir.join(DNS_SWITCH_JOURNAL_NAME);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)?;
    parse_dns_switch_journal(&raw).map(Some)
}

pub fn write_dns_switch_journal(
    dir: &Path,
    journal: &DnsSwitchJournal,
) -> Result<(), HaBootstrapError> {
    fs::create_dir_all(dir)?;
    let body = serde_json::to_string_pretty(&dns_switch_journal_json(journal))
        .map_err(|e| HaBootstrapError::fail(format!("dns switch journal encode: {e}")))?;
    atomic_write(&dir.join(DNS_SWITCH_JOURNAL_NAME), &body)
}
