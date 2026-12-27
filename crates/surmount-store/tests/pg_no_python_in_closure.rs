//! Named Heartwood T2 contract: runtime closure contains no Python and no
//! Patroni.

use surmount_store::python_scan;

#[test]
fn pg_no_python_in_closure() {
    let crate_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    python_scan::scan_crate_tree(&crate_root)
        .expect("surmount-store must not depend on Python or Patroni");
}
