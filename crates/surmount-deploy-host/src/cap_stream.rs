/// Keep stderr (or stdout if stderr is empty) in the error. Never last-line
/// truncation. Cap only a pathologically huge stream.
pub(crate) const CHECKED_STREAM_CAP: usize = 64 * 1024;

/// Front of an over-cap stream, in bytes, then walked back to a char boundary.
const CAPPED_HEAD: usize = 4 * 1024;

pub(crate) fn cap_stream(s: &str) -> String {
    if s.len() <= CHECKED_STREAM_CAP {
        return s.to_string();
    }
    let marker = format!("...[truncated, {} bytes total]...", s.len());
    let mut head_end = CAPPED_HEAD.min(s.len());
    while head_end > 0 && !s.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let tail_budget = CHECKED_STREAM_CAP.saturating_sub(head_end.saturating_add(marker.len()));
    let mut tail_start = s.len().saturating_sub(tail_budget);
    while tail_start < s.len() && !s.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    if tail_start < head_end {
        tail_start = head_end;
    }
    format!("{}{}{}", &s[..head_end], marker, &s[tail_start..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_stream_keeps_tail_of_failed_nix_build() {
        let prefix = "these 1000 derivations will be built:\n";
        let tail = concat!(
            "error: builder for '/nix/store/h00rlx1399zm2n6i6pj2642sl3x5fm3r-cargo-llvm-cov-0.9.4.drv' failed with exit code 1\n",
            "For full logs, run 'nix log /nix/store/h00rlx1399zm2n6i6pj2642sl3x5fm3r-cargo-llvm-cov-0.9.4.drv'.\n",
        );
        let mut stream = String::with_capacity(CHECKED_STREAM_CAP + prefix.len() + tail.len());
        stream.push_str(prefix);
        stream.push_str(&"x".repeat(CHECKED_STREAM_CAP));
        stream.push_str(tail);
        assert!(
            stream.len() > CHECKED_STREAM_CAP,
            "fixture must exceed the stream cap"
        );
        assert!(
            stream.starts_with(prefix),
            "fixture must start with the derivation-list head"
        );
        assert!(
            stream.ends_with(tail),
            "fixture must end with the builder-failed line and nix log hint"
        );
        let capped = cap_stream(&stream);
        assert!(
            capped.contains("cargo-llvm-cov-0.9.4"),
            "capped failed nix build must keep cargo-llvm-cov-0.9.4"
        );
        assert!(
            capped.contains("nix log"),
            "capped failed nix build must keep the nix log hint"
        );
        assert!(
            capped.starts_with(prefix),
            "capped failed nix build must keep the derivation-list head"
        );
        let marker = format!("...[truncated, {} bytes total]...", stream.len());
        assert!(
            capped.contains(&marker),
            "capped failed nix build must keep the truncation marker and original byte count"
        );
        assert!(
            capped.ends_with(tail),
            "capped failed nix build must keep the builder-failed tail"
        );
        assert!(
            capped.len() <= CHECKED_STREAM_CAP,
            "capped stream must stay at or under the stream cap"
        );
        assert_eq!(cap_stream(prefix), prefix);
        let at_cap = "z".repeat(CHECKED_STREAM_CAP);
        assert_eq!(cap_stream(&at_cap), at_cap);
    }

    #[test]
    fn cap_stream_under_cap_is_unchanged() {
        assert_eq!(cap_stream(""), "");
        let short = "builder failed\n";
        assert_eq!(cap_stream(short), short);
        let at_cap = "x".repeat(CHECKED_STREAM_CAP);
        assert_eq!(cap_stream(&at_cap), at_cap);
        let over = "x".repeat(CHECKED_STREAM_CAP + 1);
        let capped = cap_stream(&over);
        assert_ne!(capped, over);
        assert!(capped.contains("...[truncated, "));
        assert!(capped.contains(" bytes total]..."));
        assert!(capped.len() <= CHECKED_STREAM_CAP);
    }

    #[test]
    fn cap_stream_does_not_split_utf8_at_cuts() {
        let ch = "\u{1F980}";
        assert_eq!(ch.len(), 4);
        let mut stream = String::new();
        stream.push_str(&"a".repeat(CAPPED_HEAD - 2));
        stream.push_str(ch);
        stream.push_str(&"b".repeat(CHECKED_STREAM_CAP));
        stream.push_str(ch);
        assert!(stream.len() > CHECKED_STREAM_CAP);
        let capped = cap_stream(&stream);
        assert!(capped.starts_with(&"a".repeat(CAPPED_HEAD - 2)));
        assert!(
            capped[CAPPED_HEAD - 2..].starts_with("...[truncated, "),
            "head cut must back up before the straddling character"
        );
        assert!(
            capped.ends_with(ch),
            "tail must keep a trailing multi-byte character"
        );
        assert!(capped.len() <= CHECKED_STREAM_CAP);
        let marker = format!("...[truncated, {} bytes total]...", stream.len());
        assert!(capped.contains(&marker));
    }
}
