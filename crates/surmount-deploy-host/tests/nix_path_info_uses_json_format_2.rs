//! `nix path-info --json` without `--json-format` is deprecated (Nix 2.34
//! warns, and a later release makes it an error). Every path-info JSON
//! caller passes `--json-format 2`, and its parser reads format 2:
//! `.info` keyed by store path base name, `.storeDir`, `.version == 2`.
//!
//! The copy rehearsal (just deploy step 2) is the flake app
//! `apps.deploy-copy-rehearsal` (nix/deploy-copy-rehearsal.nix and .sh).
//! `just deploy-copy-rehearsal` is one `nix run` line, and the deploy
//! pipeline passes the target host, so a second host (surmount-2) needs
//! no new rehearsal code.

const JUSTFILE: &str = include_str!("../../../justfile");
const DRIVER: &str = include_str!("../../../nix/deploy-dry-run-horizon.nix");
const REHEARSAL_SH: &str = include_str!("../../../nix/deploy-copy-rehearsal.sh");
const REHEARSAL_NIX: &str = include_str!("../../../nix/deploy-copy-rehearsal.nix");
const FLAKE: &str = include_str!("../../../flake.nix");
const VENDOR_RECIPE: &str = include_str!("../src/vendor_recipe.rs");

fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim_start().starts_with('#'))
}

fn path_info_json_lines(text: &str) -> Vec<&str> {
    code_lines(text)
        .filter(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            words.contains(&"path-info") && words.contains(&"--json")
        })
        .collect()
}

#[test]
fn shell_path_info_json_passes_format_2() {
    for (name, text) in [
        ("justfile", JUSTFILE),
        ("driver", DRIVER),
        ("deploy-copy-rehearsal.sh", REHEARSAL_SH),
    ] {
        for line in path_info_json_lines(text) {
            assert!(
                line.contains("--json --json-format 2"),
                "{name}: nix path-info --json must pass --json-format 2: {line}"
            );
        }
    }
    assert!(
        !path_info_json_lines(REHEARSAL_SH).is_empty(),
        "deploy-copy-rehearsal must still read live path-info JSON"
    );
}

#[test]
fn just_rehearsal_is_a_thin_nix_run_of_the_flake_app() {
    let mut lines = JUSTFILE.lines();
    lines
        .find(|l| *l == "deploy-copy-rehearsal *args:")
        .expect("deploy-copy-rehearsal recipe header");
    let body: Vec<&str> = lines
        .take_while(|l| l.starts_with(' ') || l.starts_with('\t'))
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert_eq!(
        body,
        [r#"nix run .#deploy-copy-rehearsal -- "$@""#],
        "just deploy-copy-rehearsal must be one nix run line"
    );
    assert!(
        FLAKE.contains(
            "deploy-copy-rehearsal = import ./nix/deploy-copy-rehearsal.nix {\n            pkgs = mkPkgsBare system;"
        ),
        "apps.deploy-copy-rehearsal must import nix/deploy-copy-rehearsal.nix with mkPkgsBare"
    );
    assert!(REHEARSAL_NIX.contains("pkgs.writeShellApplication"));
    assert!(REHEARSAL_NIX.contains("builtins.readFile ./deploy-copy-rehearsal.sh"));
    assert!(REHEARSAL_NIX.contains("pkgs.jq"));
}

#[test]
fn rehearsal_host_is_a_parameter_passed_by_both_pipelines() {
    let call = r#"just deploy-copy-rehearsal --host "${target#root@}" "$activatable""#;
    assert!(JUSTFILE.contains(call), "_deploy-pipeline must pass --host");
    assert!(
        DRIVER.contains(r#"just deploy-copy-rehearsal --host "''${target#root@}" "$activatable""#),
        "horizon helper must pass --host"
    );
    assert!(REHEARSAL_SH.contains("host=surmount-1"));
    assert!(REHEARSAL_SH.contains("--host)"));
    assert!(REHEARSAL_SH.contains(r#""root@$host""#));
    assert!(
        !code_lines(REHEARSAL_SH).any(|l| l.contains("root@surmount-1")),
        "deploy-copy-rehearsal must not hardcode root@surmount-1"
    );
}

#[test]
fn rehearsal_parses_format_2_with_jq() {
    let code: Vec<&str> = code_lines(REHEARSAL_SH).collect();
    let code = code.join("\n");
    for needle in [
        "path-info --stdin --json --json-format 2",
        ".version == 2",
        "(.storeDir | type) == \"string\"",
        ".storeDir as $dir",
        "$info[ltrimstr($dir + \"/\")]",
        "jq -r --arg vendor",
    ] {
        assert!(
            code.contains(needle),
            "deploy-copy-rehearsal must contain {needle}"
        );
    }
    assert!(
        !code.contains("grep"),
        "deploy-copy-rehearsal must not grep JSON"
    );
}

#[test]
fn vendor_path_info_passes_format_2_and_parser_requires_it() {
    assert!(
        VENDOR_RECIPE.contains(r#"["path-info", "--json", "--json-format", "2", "--all"]"#),
        "just vendor path-info must pass --json-format 2"
    );
    assert!(
        !VENDOR_RECIPE.contains(r#""path-info", "--json", "--all""#),
        "bare path-info --json must not come back"
    );
    let lookup = VENDOR_RECIPE
        .split("const NAR_LOOKUP: &str = r#\"")
        .nth(1)
        .and_then(|rest| rest.split("\"#;").next())
        .expect("NAR_LOOKUP");
    for needle in [
        ".version == 2",
        ".storeDir as $dir",
        "\\($dir)/\\(.key)",
        "error(",
    ] {
        assert!(lookup.contains(needle), "NAR_LOOKUP must contain {needle}");
    }
    assert!(
        !VENDOR_RECIPE.contains(r#""path-info.json"), "[]\n""#)
            && !VENDOR_RECIPE.contains(r#"write_text(&info, "[]\n")"#),
        "path-info fallbacks must write the format 2 empty document"
    );
    assert!(VENDOR_RECIPE.contains(
        r#"const PATH_INFO_EMPTY: &str = "{\"info\":{},\"storeDir\":\"/nix/store\",\"version\":2}\n";"#
    ));
}
