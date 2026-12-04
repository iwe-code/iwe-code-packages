/// Read the label for the selected configuration.
///
/// ```
/// assert_eq!(qiwe_cargo_targets::label(), "bright");
/// ```
///
/// ```
/// panic!("sibling block ran");
/// ```
///
/// ```compile_fail
/// missing_example_name();
/// ```
pub fn label() -> &'static str {
    if cfg!(feature = "bright") { "bright" } else { "plain" }
}

pub mod extra;
