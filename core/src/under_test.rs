//! Whether this process is a test binary.
//!
//! Two things a test must never do to the person at the computer: speak
//! through their speakers, and write a made-up car into the memory the panel
//! inside a running game reads. Both did.

use std::path::Path;

/// `cfg!(test)` answers for one crate; this answers for the process, so a front
/// end's own tests are known here too.
pub fn running() -> bool {
    static ANSWER: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::current_exe().is_ok_and(|exe| is_a_test(&exe)));
    *ANSWER
}

/// Cargo gives a test binary a name ending in the build's own sixteen hex
/// digits, and no program anybody installs has one.
///
/// **The name and not the folder.** Cargo 1.100 builds tests into
/// `build/<crate>/<hash>/out` where earlier ones had `deps`, and a program
/// somebody keeps in a folder called `deps` is still their program.
fn is_a_test(exe: &Path) -> bool {
    exe.file_stem()
        .and_then(|name| name.to_str())
        .and_then(|name| name.rsplit_once('-'))
        .is_some_and(|(_, hash)| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_binary_is_known_wherever_cargo_puts_it() {
        let test = |path: &str| super::is_a_test(super::Path::new(path));
        assert!(test("target/debug/deps/ac_core-52abd71ca8b567dd"));
        assert!(test(
            "target/debug/build/ac_core/52abd71ca8b567dd/out/ac_core-52abd71ca8b567dd.exe"
        ));
        assert!(!test("target/release/ac_pro_engineer"));
        assert!(!test("/opt/rg-pro-engineer-0.6.0/rg_pro_engineer.exe"));
        assert!(!test("/opt/rg_pro_engineer-linux"));
        assert!(!test("/home/somebody/deps/rg_pro_engineer"));
    }

    #[test]
    fn the_panel_in_the_game_is_never_opened_by_a_test() {
        assert!(super::running());
        assert!(crate::overlay::shared_writer::OverlayWriter::open().is_err());
    }
}
