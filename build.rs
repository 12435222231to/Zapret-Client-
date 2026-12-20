fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!(
        "cargo:rustc-link-search=native={}",
        std::env::var("CARGO_MANIFEST_DIR").unwrap()
    );
    println!("cargo:rustc-link-arg=app.o");
    println!("cargo:rerun-if-changed=app.o");
}
