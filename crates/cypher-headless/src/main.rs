//! CLI and renderer-free service entry point.
#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    cypher_headless::run()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("cypher-headless requires Linux");
    std::process::exit(1);
}
