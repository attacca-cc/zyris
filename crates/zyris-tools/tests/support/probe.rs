//! Where cargo leaves this crate's copy of `zyris-mcp`'s probe server.
//!
//! Declared as an example in this package's manifest, pointing at the one source file in
//! `zyris-mcp`, rather than copied: a second copy of a foreign MCP server is a second thing to
//! keep in step with the protocol, and the whole value of the probe is that it is not written by
//! the code under test.
//!
//! Shared by every integration test here that needs a real MCP server, through
//! `#[path = "support/probe.rs"] mod probe;`. A directory under `tests/` with no `main.rs` is not
//! a test target of its own, so this compiles into whichever test includes it and never runs
//! alone.

/// The probe server's path, or a panic saying how to get one built.
///
/// There is no `CARGO_BIN_EXE_` for an example, and the directory a test binary sits in is not a
/// stable fact: `cargo test` puts it in `target/<profile>/deps/`, and cargo 1.100 also builds the
/// same binary under `target/<profile>/build/<package>-<hash>/out/`. So this walks up from the
/// binary and takes the first ancestor that has `examples/` beside it, which holds for both.
pub fn probe_server() -> String {
    let name = format!("mcp_probe_server{}", std::env::consts::EXE_SUFFIX);
    let mut directory = std::env::current_exe().expect("the test binary knows its own path");
    directory.pop();
    let mut searched = Vec::new();
    for ancestor in directory.ancestors().take(8) {
        let path = ancestor.join("examples").join(&name);
        if path.is_file() {
            return path
                .into_os_string()
                .into_string()
                .expect("a path cargo produced is UTF-8");
        }
        searched.push(path);
    }
    panic!(
        "the `mcp_probe_server` example is not under {}. `cargo test` builds examples; a narrower \
         selection such as `cargo test --test servers_come_and_go` does not. Run \
         `cargo test -p zyris-tools`.",
        searched
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", "),
    )
}
