/// Preferred copy order for Vaultwarden tables (parents before children).
/// Unknown tables are inserted by SQLite foreign-key topology after this list.
pub const PREFERRED_TABLE_ORDER: &[&str] = &[
    "users",
    "organizations",
    "invitations",
    "ciphers",
    "collections",
    "devices",
    "folders",
    "twofactor",
    "twofactor_incomplete",
    "sends",
    "users_organizations",
    "org_policies",
    "organization_api_key",
    "emergency_access",
    "groups",
    "sso_users",
    "user_signature_key_pairs",
    "webauthn_credentials",
    "auth_requests",
    "event",
    "attachments",
    "ciphers_collections",
    "folders_ciphers",
    "favorites",
    "archives",
    "users_collections",
    "groups_users",
    "collections_groups",
    "sends_otp",
    "__diesel_schema_migrations",
];

pub fn is_internal_sqlite_table(name: &str) -> bool {
    name.starts_with("sqlite_") || name == "sqlite_sequence"
}

/// Double-quote a PostgreSQL or SQLite identifier.
pub fn quote_ident(name: &str) -> String {
    let mut out = String::from("\"");
    for c in name.chars() {
        if c == '"' {
            out.push_str("\"\"");
        } else {
            out.push(c);
        }
    }
    out.push('"');
    out
}

/// Preferred names first, then `rest` in the given order.
pub fn preferred_then_rest(names: &[String], rest: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for t in PREFERRED_TABLE_ORDER {
        if names.iter().any(|n| n == t) {
            out.push((*t).to_string());
        }
    }
    out.extend(rest);
    out
}
