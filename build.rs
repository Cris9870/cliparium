fn main() {
    for file in ["resources/cliparium.rc", "resources/cliparium.manifest", "icons/icon.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    let version = env!("CARGO_PKG_VERSION");
    let macros =
        [format!("VERSION_NUMBERS={},0", version.replace('.', ",")), format!("VERSION_TEXT=\"{version}\"")];
    // Also for the tests: some controls only exist with the manifest.
    embed_resource::compile_for_everything("resources/cliparium.rc", embed_resource::ParamsMacros(&macros))
        .manifest_required()
        .unwrap();
}