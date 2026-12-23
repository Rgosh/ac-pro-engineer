//! A name that is one folder or file, and never a way out of the one it is in.
//!
//! **A track, a layout and a car are names somebody else chose.** They arrive
//! in a reading over the network, in a server's listing, in an archive and in
//! a mod's own files, and every one of them ends up joined to a folder on this
//! disk. `Path::join` does what it is asked: `..` climbs, an absolute path
//! replaces the folder outright, and on Windows `\\host\share` opens a
//! connection to a machine of the sender's choosing and signs in to it.
//!
//! So the question is asked in one place, before the join, by everything that
//! makes a path out of such a name.

/// `name`, when it is exactly one plain path component, and nothing otherwise.
///
/// **The same answer on every system**, rather than what this one's separators
/// happen to be: a game's folder under Proton is read by Windows code too, and
/// a rule that differs between the two is a rule only one of them is tested
/// against. Dots and spaces alone are refused with `.` and `..`, because
/// Windows drops them from the end of a name and `.. ` is `..` again.
///
/// Refused rather than cleaned: a cleaned name is the name of something else,
/// and what is being asked for here is a folder the game made.
pub fn plain_name(name: &str) -> Option<&str> {
    let only_dots = name.chars().all(|c| c == '.' || c == ' ');
    let climbs = name.contains(['/', '\\', ':', '\0']);
    (!only_dots && !climbs).then_some(name)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every way out of a folder a name can be, for the tests of the places
    /// that join one.
    pub(crate) const WAYS_OUT: &[&str] = &[
        "",
        ".",
        "..",
        ".. ",
        "...",
        "../outside",
        "..\\outside",
        "spa/../../outside",
        "/etc",
        "\\\\host\\share",
        "//host/share",
        "C:",
        "C:\\Windows",
        "C:outside",
        "spa:stream",
        "spa\0",
    ];

    #[test]
    fn a_name_that_leaves_its_folder_is_refused() {
        for name in WAYS_OUT {
            assert_eq!(plain_name(name), None, "{name:?} was taken for a name");
        }
    }

    /// Names as they are on real disks, mods' included.
    #[test]
    fn the_names_the_game_uses_are_kept() {
        for name in [
            "spa",
            "ks_nordschleife",
            "layout_gp",
            "long-island.v1.2",
            "-",
            "Mazda MX5 (2016)",
            "..hidden",
            "piste_été",
            "100%_drift+",
        ] {
            assert_eq!(plain_name(name), Some(name));
        }
    }
}
