//! Adds the details Windows shows under Properties and in Task Manager.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    add_details();
}

#[cfg(windows)]
fn add_details() {
    let mut details = winresource::WindowsResource::new();
    // The versions come from Cargo.toml. Task Manager uses the description as the name.
    details
        .set("ProductName", "FlutterLink")
        .set("FileDescription", "FlutterLink")
        .set("OriginalFilename", "flutterlink.exe");
    if let Err(error) = details.compile_for("flutterlink") {
        // The GNU tools need a C preprocessor for this, which is not worth requiring
        // for development. Releases are built with MSVC.
        let gnu = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "gnu");
        assert!(gnu, "could not add the details to flutterlink.exe: {error}");
        println!("cargo:warning=flutterlink.exe has no product details: {error}");
    }
}
