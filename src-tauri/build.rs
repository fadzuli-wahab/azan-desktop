fn main() {
    // Android: the audio library (oboe, C++) needs the C++ runtime linked into
    // the app library, or the app crashes on start ("__cxa_pure_virtual").
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=c++_static");
        println!("cargo:rustc-link-lib=c++abi");
    }
    tauri_build::build()
}
