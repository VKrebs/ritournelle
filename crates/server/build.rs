//! The web page is carried inside the program. Cargo does not see by itself that
//! its files were added or replaced, so it is told where to look.

fn main() {
    println!("cargo::rerun-if-changed=../../web/dist");
}
