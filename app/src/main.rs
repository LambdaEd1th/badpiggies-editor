#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> impl std::process::Termination {
    badpiggies_editor_app::run()
}

// The Native Shell Web packager hosts the library component, not this binary.
#[cfg(target_arch = "wasm32")]
fn main() {}
