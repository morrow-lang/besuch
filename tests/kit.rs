//! Runs the tests inside `src/ui.mr`.
#![allow(clippy::unwrap_used)]

use morrow::{CompileOptions, Limits, SourceSet, compile_with_sources, run_tests};

#[test]
fn the_script_kit_passes_its_own_tests() {
    let mut sources = SourceSet::new();
    sources.add("ui", include_str!("../src/ui.mr")).unwrap();
    let options = CompileOptions {
        include_tests: true,
        ..CompileOptions::default()
    };
    let (program, _) = compile_with_sources(&sources, "ui", &options).unwrap();
    let report = run_tests(&program, Limits::default());
    assert_eq!(report.results.len(), 3);
    for case in &report.results {
        assert!(case.passed, "{}: {:?}", case.name, case.trap);
    }
}
