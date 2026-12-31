fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../assets/numspace-icon.ico")
            .compile()
            .expect("embed icon");
    }
    println!("cargo:rerun-if-changed=../../assets/numspace-icon.ico");
}
