fn main() {
    println!("cargo:rerun-if-changed=glasstab.rc");
    println!("cargo:rerun-if-changed=assets/glasstab.ico");
    embed_resource::compile("glasstab.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("could not embed the app icon (needs the Windows SDK resource compiler, rc.exe)");
}
