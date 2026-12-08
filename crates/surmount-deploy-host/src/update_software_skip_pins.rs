//! Hand pins under nix/packages that update-software must not bump.
//!
//! `nix-upstream-binary.nix` is the inner Nix 2.36.0 binary FOD. GitHub
//! latest is not this pin. Tag 2.36.1 is 404. Leave 2.36.0.

/// True when discover_hand_pins must skip this file instead of requiring
/// an upstream mapping.
pub fn skip_hand_pin(file_name: &str) -> bool {
    matches!(file_name, "nix-upstream-binary.nix" | "stalwart-mail.nix")
}

#[cfg(test)]
mod tests {
    use super::skip_hand_pin;

    #[test]
    fn nix_upstream_binary_is_skipped() {
        assert!(skip_hand_pin("nix-upstream-binary.nix"));
        assert!(!skip_hand_pin("lean4.nix"));
        assert!(!skip_hand_pin("arti-onion-service.nix"));
    }

    #[test]
    fn skip_hand_pin_stalwart_mail_is_true_arti_stays_false() {
        assert!(skip_hand_pin("stalwart-mail.nix"));
        assert!(!skip_hand_pin("arti-onion-service.nix"));
    }
}
