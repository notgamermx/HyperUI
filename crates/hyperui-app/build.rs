fn main() {
    println!("cargo:rerun-if-changed=assets/hyperui.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/hyperui.ico", "1");
        res.set("ProductName", "HyperUI");
        res.set(
            "FileDescription",
            "HyperUI — Windows 11 Floating Liquid-Glass Shell",
        );
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows app icon: {err}");
        }
    }
}
