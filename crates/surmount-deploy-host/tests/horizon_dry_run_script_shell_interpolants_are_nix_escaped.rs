//! Every bash `${` meant as shell expansion inside the writeTextFile
//! indented string of `nix/deploy-dry-run-horizon.nix` must be
//! Nix-escaped as `''${`.
//!
//! Unique remaining this dest-contract would have caught: line 142
//! `walk="${PPID:-}"` is Nix antiquotation of `PPID:-`, so
//! `nix run .#deploy-dry-run` cannot instantiate `apps.deploy-dry-run`.
//! Line 93 already emits bash `${PPID:-}` as Nix `walk="''${PPID:-}"`.
//! Substring `PPID` alone is not enough: both the escaped form and the
//! parse-breaking form contain `PPID`.
//!
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! nest extra-disk `--store`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "walk=\"${PPID:-}\" is Nix antiquotation of PPID:-; ",
    "apps.deploy-dry-run cannot instantiate; escape like line 93 ",
    "walk=\"''${PPID:-}\""
);

const TEXT_OPEN: &str = "text = ''";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

/// Body of the writeTextFile indented string (`text = '' ... '';`).
fn write_text_indented_body(src: &str) -> &str {
    let open = src.find(TEXT_OPEN).unwrap_or_else(|| {
        panic!("writeTextFile `{TEXT_OPEN}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    let after_open = &src[open + TEXT_OPEN.len()..];
    let close = after_open.find("\n    '';").unwrap_or_else(|| {
        panic!("writeTextFile indented-string closer missing; unique remaining {UNIQUE_REMAINING}")
    });
    &after_open[..close]
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Shell parameter-expansion operator after the identifier:
/// `:-` `:=` `:?` `:+` `%` `%%` `#` `##` `/`.
fn looks_like_shell_param_expansion(interior: &str) -> bool {
    let ident_end = interior
        .find(|c: char| !is_ident_continue(c))
        .unwrap_or(interior.len());
    if ident_end == 0 || !is_ident_start(interior.chars().next().unwrap_or('\0')) {
        return false;
    }
    let rest = &interior[ident_end..];
    rest.starts_with(":-")
        || rest.starts_with(":=")
        || rest.starts_with(":?")
        || rest.starts_with(":+")
        || rest.starts_with('%')
        || rest.starts_with('#')
        || rest.starts_with('/')
}

struct UnescapedShell {
    line_no: usize,
    snippet: String,
}

fn line_number_at(src: &str, byte_index: usize) -> usize {
    src[..byte_index].bytes().filter(|b| *b == b'\n').count() + 1
}

/// Unescaped `${` (not preceded by `''`) whose interior is a bash
/// parameter expansion. Intended Nix interpolants such as
/// `${pkgs.runtimeShell}` and `${wrapPath}` are not shell expansions.
fn unescaped_shell_interpolants(body: &str) -> Vec<UnescapedShell> {
    let mut found = Vec::new();
    let bytes = body.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'$' && bytes[i + 1] == b'{' {
            let escaped = i >= 2 && bytes[i - 2] == b'\'' && bytes[i - 1] == b'\'';
            if let Some(rel) = body[i + 2..].find('}') {
                let interior = &body[i + 2..i + 2 + rel];
                if !escaped && looks_like_shell_param_expansion(interior) {
                    let line_no = line_number_at(body, i);
                    let line = body[i..]
                        .lines()
                        .next()
                        .unwrap_or(interior)
                        .trim()
                        .to_string();
                    found.push(UnescapedShell {
                        line_no,
                        snippet: line,
                    });
                }
                i += 2 + rel + 1;
                continue;
            }
        }
        i += 1;
    }
    found
}

#[test]
fn horizon_dry_run_script_shell_interpolants_are_nix_escaped() {
    let src = driver_text();
    let body = write_text_indented_body(src);
    assert!(
        body.contains("PPID"),
        "indented script must still walk PPID; unique remaining {UNIQUE_REMAINING}"
    );
    let unescaped = unescaped_shell_interpolants(body);
    assert!(
        unescaped.is_empty(),
        "every bash ${{ in the writeTextFile indented string must be Nix-escaped as ''${{; unescaped shell interpolant at indented-string line {} (`{}`); unique remaining {UNIQUE_REMAINING}",
        unescaped[0].line_no,
        unescaped[0].snippet
    );
}
