fn main() {
    println!("cargo:rerun-if-changed=resources/windows/rustshell.rc");
    println!("cargo:rerun-if-changed=assets/windows/rustshell.ico");
    println!("cargo:rerun-if-changed=../../assets/branding/rustshell-logo.png");

    #[cfg(target_os = "windows")]
    embed_resource::compile("resources/windows/rustshell.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("embed the RustShell application icon");
}
