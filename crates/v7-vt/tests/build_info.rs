#[test]
fn library_reports_its_version_and_mode() {
    let info = v7_vt::build_info();
    assert!(info.version.contains('.'), "{info:?}");
    assert_eq!(info.optimize, "ReleaseFast");
}

#[test]
fn build_provenance_is_recorded() {
    assert!(
        v7_vt::ZIG_VERSION.starts_with("0."),
        "{}",
        v7_vt::ZIG_VERSION
    );
    assert!(
        v7_vt::GHOSTTY_SOURCE.starts_with('v'),
        "{}",
        v7_vt::GHOSTTY_SOURCE
    );
    assert!(v7_vt::PATCHES.parse::<u32>().is_ok_and(|n| n > 0));
}
