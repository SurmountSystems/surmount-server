//! Fleet-scanner status row: stored 0015 `fleet-probe` `delta` fields.
//!
//! Ingest reads rows already stored on this host. This module does not open
//! a socket and does not start a session bus.

/// Spec 0015 Clause 4.17 item 6 field names, in that order.
pub fn fleet_probe_delta_field_names() -> &'static [&'static str] {
    &[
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
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Named contract: the row emits exactly the ten frozen `delta` fields.
    #[test]
    fn fleet_scanner_row_emits_ten_delta_fields() {
        let names = fleet_probe_delta_field_names();
        assert_eq!(
            names.len(),
            10,
            "fleet-probe delta must emit exactly ten fields; got {names:?}"
        );
        assert_eq!(
            names,
            [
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
            ]
        );
    }
}
