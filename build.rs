fn main() {
    println!("cargo:rerun-if-changed=glasstab.rc");
    println!("cargo:rerun-if-changed=assets/glasstab.ico");
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!("VERSION_NUMBERS={},0", version.replace('.', ",")),
        format!("VERSION_TEXT=\"{version}\""),
    ];
    embed_resource::compile("glasstab.rc", &macros)
        .manifest_optional()
        .expect("could not embed the app icon and version (needs the Windows SDK resource compiler, rc.exe)");
}
