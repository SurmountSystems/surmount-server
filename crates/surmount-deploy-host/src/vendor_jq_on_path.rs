//! just vendor requires nix, jq, and tar on PATH.
//!
//! The mail-host wrap must put `pkgs.jq` on that PATH. A missing jq is a
//! product miss, not an operator leftover.

/// Tools `just vendor` refuses to start without.
pub fn vendor_required_tools() -> &'static [&'static str] {
    &["nix", "jq", "tar"]
}

/// Fail-closed stderr when a required tool is absent from PATH.
pub fn vendor_tool_not_on_path_message(tool: &str) -> String {
    format!("just vendor: {tool} is not on PATH.")
}

/// First required tool that `on_path` does not find.
pub fn first_missing_vendor_tool<F>(on_path: F) -> Option<&'static str>
where
    F: Fn(&str) -> bool,
{
    vendor_required_tools()
        .iter()
        .copied()
        .find(|tool| !on_path(tool))
}

#[cfg(test)]
mod tests {
    use super::{
        first_missing_vendor_tool, vendor_required_tools, vendor_tool_not_on_path_message,
    };

    #[test]
    fn missing_jq_fails_closed() {
        let on_path = |name: &str| matches!(name, "nix" | "tar");
        assert_eq!(first_missing_vendor_tool(on_path), Some("jq"));
        assert_eq!(
            vendor_tool_not_on_path_message("jq"),
            "just vendor: jq is not on PATH."
        );
    }

    #[test]
    fn wrap_path_with_jq_nix_and_tar_is_ready() {
        let on_path = |name: &str| matches!(name, "nix" | "jq" | "tar");
        assert_eq!(first_missing_vendor_tool(on_path), None);
        assert_eq!(vendor_required_tools(), &["nix", "jq", "tar"]);
    }

    #[test]
    fn wrap_make_bin_path_includes_pkgs_jq() {
        let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
        assert!(
            wrap.contains("pkgs.jq"),
            "surmount-deploy-host wrap PATH must include pkgs.jq"
        );
        assert!(
            wrap.contains("pkgs.gnutar"),
            "surmount-deploy-host wrap PATH must include pkgs.gnutar"
        );
        assert!(
            wrap.contains("pkgs.coreutils"),
            "surmount-deploy-host wrap PATH must include pkgs.coreutils so wrap bash can run mkdir"
        );
        assert!(
            wrap.contains("pkgs.gnused"),
            "surmount-deploy-host wrap PATH must include pkgs.gnused so wrap bash can run sed"
        );
        assert!(
            wrap.contains("pkgs.gnugrep"),
            "surmount-deploy-host wrap PATH must include pkgs.gnugrep so wrap bash can run grep"
        );
        assert!(
            wrap.contains("pkgs.util-linux"),
            "surmount-deploy-host wrap PATH must include pkgs.util-linux so wrap bash can run mount"
        );
        assert!(
            wrap.contains("pkgs.systemd"),
            "surmount-deploy-host wrap PATH must include pkgs.systemd so wrap bash can run systemctl"
        );
        assert!(
            !wrap.contains("pkgs.openssh"),
            "surmount-deploy-host wrap PATH must not include pkgs.openssh"
        );
    }

    #[test]
    fn missing_jq_message_matches_prepare() {
        assert_eq!(
            vendor_tool_not_on_path_message("jq"),
            "just vendor: jq is not on PATH."
        );
    }
}
