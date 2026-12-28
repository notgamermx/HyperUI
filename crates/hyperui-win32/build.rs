fn main() {
    println!("cargo:rerun-if-changed=native/hyperui_native.cpp");

    cc::Build::new()
        .cpp(true)
        .file("native/hyperui_native.cpp")
        .flag_if_supported("/std:c++20")
        .flag_if_supported("/EHsc")
        .flag_if_supported("/W3")
        .compile("hyperui_native");

    for lib in ["user32", "gdi32", "shell32", "ole32", "windowscodecs"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
