fn main() {
    println!("cargo:rerun-if-changed=assets/loudkey.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() != Some("windows") {
        return;
    }
    // give the exe its icon and the version information in its properties dialog.
    // needs rc.exe from the Windows SDK, which the MSVC toolchain cargo already uses.
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/loudkey.ico");
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the icon: {e}");
    }
}
