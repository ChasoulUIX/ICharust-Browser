fn main() {
    // WebKitGTK/JSC/libsoup development packages are not required to compile
    // the Rust bindings (they ship pre-generated FFI). On systems that only
    // have the runtime libraries, link against the local `vendor/lib` shims.
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    println!("cargo:rustc-link-search=native={manifest_dir}/vendor/lib");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=assets");
}
