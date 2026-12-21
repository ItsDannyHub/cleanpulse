use std::env;
use std::process::{exit, Command};

/// Cross-platform build helper used on Windows LLVM-MinGW UCRT hosts where the default
/// Rust host target is `x86_64-pc-windows-gnu` (MSVCRT) while C toolchains target UCRT.
///
/// Passes `-C link-self-contained=yes` only to host build scripts and leaves
/// `x86_64-pc-windows-gnullvm` target binaries linking natively against LLVM-MinGW UCRT.
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        exit(1);
    }
    let is_gnullvm = args
        .windows(2)
        .any(|w| w[0] == "--target" && w[1] == "x86_64-pc-windows-gnullvm");

    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]);
    if is_gnullvm {
        cmd.args(["-C", "linker=x86_64-w64-mingw32-clang"]);
    } else {
        cmd.args(["-C", "link-self-contained=yes"]);
    }
    let status = cmd.status().expect("failed to invoke rustc");
    exit(status.code().unwrap_or(1));
}
