/// Puts the logo into the .exe, and has Windows ask for administrator rights at each start: without them it tells the
/// frames per second only to members of its group "Performance Log Users".
fn main() {
    println!("cargo::rerun-if-changed=logo/logo.res");
    println!("cargo::rustc-link-arg-bins=logo/logo.res");
    // not in the debug build, whose tests have to start without that question
    if std::env::var("PROFILE").unwrap() == "release" {
        println!("cargo::rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo::rustc-link-arg-bins=/MANIFESTUAC:level='requireAdministrator'");
    }
}
