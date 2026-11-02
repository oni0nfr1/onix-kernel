use std::path::PathBuf;

fn main() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("linker")
        .join("x86_64.ld");

    println!("cargo:rerun-if-changed={}", script.display());
    println!("cargo:rustc-link-arg-bin=onix-kernel=-T{}", script.display());
}
