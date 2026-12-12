//! `nix path-info --json` without `--json-format` is deprecated (Nix 2.34
//! warns, and a later release makes it an error). Every path-info JSON
//! caller passes `--json-format 2`, and its parser reads format 2:
//! `.info` keyed by store path base name, `.storeDir`, `.version == 2`.
//!
//! The copy rehearsal (just deploy step 6) is Rust:
//! `deploy_pipeline::copy_rehearsal`, parsed with serde_json. The flake
//! app `apps.deploy-copy-rehearsal` is the surmount-deploy-host recipe
//! app, and `just deploy-copy-rehearsal` is one `nix run --builders ''`
//! line. The host is a parameter, so surmount-2 needs no new code.

const JUSTFILE: &str = include_str!("../../../justfile");
const PIPELINE: &str = include_str!("../src/deploy_pipeline.rs");
const APPS: &str = include_str!("../../../nix/just-recipe-apps.nix");
const FLAKE: &str = include_str!("../../../flake.nix");
const VENDOR_RECIPE: &str = include_str!("../src/vendor_recipe.rs");

fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim_start().starts_with("//"))
}

fn path_info_json_lines(text: &str) -> Vec<&str> {
    code_lines(text)
        .filter(|l| l.contains("path-info") && l.contains("--json") && !l.contains("ToolError"))
        .collect()
}

/// Production half of deploy_pipeline.rs (before the unit tests).
fn pipeline_code() -> &'static str {
    PIPELINE.split("#[cfg(test)]").next().unwrap_or("")
}

#[test]
fn path_info_json_passes_format_2() {
    for (name, text) in [
        ("justfile", JUSTFILE),
        ("deploy_pipeline.rs", pipeline_code()),
    ] {
        for line in path_info_json_lines(text) {
            assert!(
                line.contains("--json --json-format 2"),
                "{name}: nix path-info --json must pass --json-format 2: {line}"
            );
        }
    }
    assert!(
        pipeline_code().contains("path-info --stdin --json --json-format 2"),
        "copy rehearsal must still read live path-info --stdin --json --json-format 2"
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
        [r#"nix run --builders '' .#deploy-copy-rehearsal -- "$@""#],
        "just deploy-copy-rehearsal must be one nix run --builders '' line"
    );
    assert!(
        APPS.contains("\"deploy-copy-rehearsal\""),
        "apps.deploy-copy-rehearsal must be a surmount-deploy-host recipe app"
    );
    assert!(
        !FLAKE.contains("deploy-copy-rehearsal = import"),
        "flake.nix must not override apps.deploy-copy-rehearsal with a shell app"
    );
}

#[test]
fn rehearsal_host_is_a_parameter_passed_by_the_pipeline() {
    let code = pipeline_code();
    assert!(code.contains("pub const DEFAULT_HOST: &str = \"surmount-1\";"));
    assert!(
        code.contains("\"--host\""),
        "rehearsal and pipeline must take --host"
    );
    assert!(
        code.contains("\"--vendor-store\""),
        "rehearsal must take --vendor-store"
    );
    assert!(code.contains("format!(\"root@{}\", self.host)"));
    assert!(
        code.contains("copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?"),
        "run_pipeline must rehearse on the same Target it deploys"
    );
    assert!(
        !code_lines(code).any(|l| l.contains("root@surmount-1")),
        "deploy_pipeline.rs must not hardcode root@surmount-1"
    );
}

#[test]
fn rehearsal_parses_format_2_with_serde_json() {
    let code = pipeline_code();
    for needle in [
        "serde_json::from_str",
        "\"version\"",
        "\"storeDir\"",
        "\"info\"",
        "is not --json-format 2",
    ] {
        assert!(
            code.contains(needle),
            "copy rehearsal must contain {needle}"
        );
    }
    assert!(!code.contains("grep -F '\"version\""), "must not grep JSON");
    assert!(!code.contains("jq "), "must not shell out to jq for JSON");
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
