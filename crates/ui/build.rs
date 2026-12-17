fn main() {
    // The headless test harness finds elements by their text: that needs debug info.
    let headless = std::env::var_os("CARGO_FEATURE_HEADLESS").is_some();
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(headless);
    slint_build::compile_with_config("ui/app.slint", config).expect("Slint UI compiles");
}
