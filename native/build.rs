fn main() {
    println!("cargo:rerun-if-changed=src/frameview.cpp");
    if std::env::var_os("CARGO_FEATURE_FRAMEVIEW").is_none() {
        return;
    }
    let sdk = std::path::Path::new(
        r"C:\Program Files\NVIDIA Corporation\FrameViewSDK\SDK\Public_Release",
    );
    let obj = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("frameview.obj");
    assert!(
        std::process::Command::new("cl.exe")
            .args(["/nologo", "/c", "/O2", "/EHsc", "/MD", "/I"])
            .arg(sdk)
            .arg("src/frameview.cpp")
            .arg(format!("/Fo{}", obj.display()))
            .status()
            .expect("Use the x64 MSVC developer shell")
            .success()
    );
    println!("cargo:rustc-link-arg={}", obj.display());
    println!(
        "cargo:rustc-link-arg={}",
        sdk.join("FvSDK_x64.lib").display()
    );
}
