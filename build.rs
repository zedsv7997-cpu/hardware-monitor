/// Puts the logo into the .exe.
fn main() {
    println!("cargo::rerun-if-changed=logo/logo.res");
    println!("cargo::rustc-link-arg-bins=logo/logo.res");
}
