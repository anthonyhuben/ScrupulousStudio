use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=SDKROOT");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    let clang = Command::new("xcrun")
        .args(["--sdk", "macosx", "--find", "clang"])
        .output()
        .expect("xcrun is required to locate Apple's Clang runtime");
    assert!(clang.status.success(), "xcrun could not locate clang");
    let clang = String::from_utf8(clang.stdout)
        .expect("xcrun returned a non-UTF-8 clang path")
        .trim()
        .to_owned();

    let resource_dir = Command::new(&clang)
        .arg("--print-resource-dir")
        .output()
        .expect("Apple clang could not report its resource directory");
    assert!(
        resource_dir.status.success(),
        "Apple clang could not report its resource directory"
    );
    let resource_dir = String::from_utf8(resource_dir.stdout)
        .expect("Apple clang returned a non-UTF-8 resource directory")
        .trim()
        .to_owned();
    let runtime_dir = Path::new(&resource_dir).join("lib/darwin");
    let runtime = runtime_dir.join("libclang_rt.osx.a");
    assert!(
        runtime.is_file(),
        "Apple Clang runtime archive is missing: {}",
        runtime.display()
    );

    println!("cargo:rustc-link-search=native={}", runtime_dir.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
