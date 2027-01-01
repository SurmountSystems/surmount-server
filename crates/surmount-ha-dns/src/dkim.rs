//! DKIM selector names. Each host signs only with its own selectors.

pub const SELECTOR_S1_ED25519: &str = "surmount-1-ed25519-1";
pub const SELECTOR_S1_RSA: &str = "surmount-1-rsa-1";
pub const SELECTOR_S2_ED25519: &str = "surmount-2-ed25519-1";
pub const SELECTOR_S2_RSA: &str = "surmount-2-rsa-1";

pub fn selectors_for_host(host: &str) -> Vec<String> {
    match host {
        "surmount-1" => vec![SELECTOR_S1_ED25519.to_string(), SELECTOR_S1_RSA.to_string()],
        "surmount-2" => vec![SELECTOR_S2_ED25519.to_string(), SELECTOR_S2_RSA.to_string()],
        _ => Vec::new(),
    }
}

pub fn dkim_rr_name(selector: &str) -> String {
    format!("{selector}._domainkey")
}

pub fn dkim_public_txt(selector: &str) -> String {
    if selector.contains("ed25519") {
        format!("v=DKIM1; k=ed25519; p=PUBLIC-{selector}")
    } else {
        format!("v=DKIM1; k=rsa; p=PUBLIC-{selector}")
    }
}
