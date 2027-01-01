//! `just vendor` treats the 2.36.0 pin as nix present when wrap PATH
//! dangles after NVMe GC. `Ctx::nix` execs `resolve_tool("nix")`, not
//! PATH-only `"nix"`. jq and tar stay required.

use std::path::Path;

use surmount_deploy_host::{
    first_missing_vendor_tool, pinned_nix_executable, resolve_tool, vendor_nix_command,
    vendor_nix_is_present, vendor_required_tools,
};

#[test]
fn vendor_prepare_treats_pinned_nix_as_present() {
    let src = include_str!("../src/vendor_recipe.rs");
    assert!(
        src.contains("pinned_nix_executable"),
        "prepare/command_on_path must treat pinned_nix_executable as nix present: missing pin check"
    );
    assert!(
        src.contains("resolve_tool(\"nix\")"),
        "vendor nix spawn must call resolve_tool(\"nix\")"
    );

    let nix_start = src.find("fn nix(&self)").expect("Ctx::nix");
    let nix_after = &src[nix_start..];
    let nix_end = nix_after[1..]
        .find("\n    fn ")
        .map(|i| i + 1)
        .unwrap_or(nix_after.len());
    let nix_fn = &nix_after[..nix_end];
    assert!(
        nix_fn.contains("vendor_nix_command") || nix_fn.contains("resolve_tool(\"nix\")"),
        "Ctx::nix must use resolve_tool(\"nix\"): {nix_fn}"
    );
    assert!(
        !nix_fn.contains("Command::new(\"nix\")"),
        "Ctx::nix must not use Command::new(\"nix\"): {nix_fn}"
    );
    assert!(
        !nix_fn.contains("self.tool(\"nix\")"),
        "Ctx::nix must not spawn PATH-only tool(\"nix\"): {nix_fn}"
    );

    let jq = include_str!("../src/vendor_jq_on_path.rs");
    assert_eq!(vendor_required_tools(), &["nix", "jq", "tar"]);
    assert!(
        jq.contains("\"nix\", \"jq\", \"tar\"") || jq.contains("&[\"nix\", \"jq\", \"tar\"]"),
        "vendor_jq_on_path still requires nix, jq, and tar"
    );
    assert_eq!(first_missing_vendor_tool(|n| n != "jq"), Some("jq"));
    assert_eq!(first_missing_vendor_tool(|n| n != "tar"), Some("tar"));
    assert_eq!(first_missing_vendor_tool(|_| true), None);

    let cmd = vendor_nix_command();
    let program = Path::new(cmd.get_program());
    let resolved = resolve_tool("nix");
    assert_eq!(program, resolved.as_path(), "{program:?} vs {resolved:?}");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        args.windows(3)
            .any(|w| { w[0] == "--option" && w[1] == "build-users-group" && w[2].is_empty() }),
        "vendor_nix_command must pass --option build-users-group with an empty group: {args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| { w[0] == "--extra-experimental-features" && w[1] == "nix-command flakes" }),
        "vendor_nix_command must pass --extra-experimental-features as one token nix-command flakes: {args:?}"
    );
    if pinned_nix_executable().is_some() {
        assert_ne!(
            program,
            Path::new("nix"),
            "when a pin exists, Ctx::nix program must not be bare nix"
        );
        assert!(
            vendor_nix_is_present(),
            "pinned_nix_executable present means vendor treats nix as present"
        );
    }
}
