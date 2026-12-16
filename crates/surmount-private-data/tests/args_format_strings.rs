//! Dest-contract: Rust format strings do not support field access.
//! `{bare.message}` fails rustc with "invalid format string: field access isn't
//! supported". ParseError implements Display, so `{bare}` still prints the
//! bare-arg error message.

const ARGS: &str = include_str!("../src/args.rs");

#[test]
fn args_format_strings_must_not_use_field_access() {
    assert!(
        !ARGS.contains("{bare.message}"),
        "Rust format strings do not support field access like {{bare.message}}"
    );
    assert!(
        ARGS.contains("--git-hook requires pre-commit or pre-push"),
        "the product must still print the bare-arg error message"
    );
    assert!(
        ARGS.contains("assert!(!bare.message.contains(\"unknown argument\")"),
        "do not delete the assert that the bare-arg error is not unknown argument"
    );
    let prints_via_display = ARGS.contains(", \"{bare}\")");
    let prints_via_field = ARGS.contains(", \"{}\", bare.message");
    assert!(
        prints_via_display || prints_via_field,
        "the assert must still print the bare-arg error via Display or bare.message"
    );
}
