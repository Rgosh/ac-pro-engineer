//! Whether a downloaded release file is the one that was published.
//!
//! Two things state a release asset's SHA-256, and neither costs a second
//! opinion about where to look: GitHub's API gives every asset a `digest`
//! (`sha256:…`), computed when the file was uploaded, and `dist` publishes a
//! `<name>.sha256` beside each archive, computed on the machine that built it.
//!
//! **Every one that is there has to match.** One that is listed and cannot be
//! read is a refusal, not a shrug: whoever can make a checksum unreadable is
//! exactly who it is there for.
//!
//! **And with neither there, nothing is installed.** Accepting it would leave
//! the check optional for whoever answers in GitHub's place — leaving a field
//! out is easier than forging it. It costs no real release: every asset of
//! both repositories, back to v0.1.2, carries a digest.
//!
//! **This is not a signature.** The checksum comes from the same account as
//! the file, so it catches a broken or substituted download and not somebody
//! who can publish a release. That needs a key kept off GitHub.

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// A `.sha256` file is one line; anything longer is something else.
const SIDECAR_CAP: u64 = 4096;

/// What the release page states about one asset's contents.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Published {
    /// GitHub's own `digest` field, as it came.
    pub digest: Option<String>,
    /// Where the asset's `.sha256` is, when the release has one.
    pub sidecar: Option<String>,
}

impl Published {
    /// What is stated about the asset called `name`, given the `digest` it
    /// came with and every `(name, url)` in the same release.
    pub fn of<'a>(
        name: &str,
        digest: Option<&str>,
        mut assets: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Published {
        let wanted = format!("{name}.sha256");
        Published {
            digest: digest.map(str::to_string),
            sidecar: assets
                .find(|(other, _)| other.eq_ignore_ascii_case(&wanted))
                .map(|(_, url)| url.to_string()),
        }
    }

    /// The SHA-256 the file has to have, in lower-case hex.
    ///
    /// Blocking when there is a `.sha256` to read, so called where the
    /// download itself is — see [`crate::net`].
    pub fn expected(&self, client: &reqwest::blocking::Client) -> Result<String, String> {
        let stated = match self.digest.as_deref().and_then(|d| d.split_once(':')) {
            Some((kind, hex)) if kind.eq_ignore_ascii_case("sha256") => {
                Some(sha256_in(hex).ok_or_else(|| "GitHub's digest did not read".to_string())?)
            }
            // An algorithm this build does not know states nothing it can use.
            _ => None,
        };
        let beside = match &self.sidecar {
            Some(url) => {
                let answer = client
                    .get(url)
                    .send()
                    .and_then(|answer| answer.error_for_status())
                    .map_err(|e| format!("could not fetch the published checksum: {e}"))?;
                let text = crate::net::text_capped(answer, SIDECAR_CAP)?;
                Some(
                    sha256_in(&text)
                        .ok_or_else(|| "the published checksum did not read".to_string())?,
                )
            }
            None => None,
        };
        match (stated, beside) {
            (Some(a), Some(b)) if a != b => {
                Err("the release states two different checksums".to_string())
            }
            (Some(hex), _) | (None, Some(hex)) => Ok(hex),
            (None, None) => Err("the release states no checksum to check it against".to_string()),
        }
    }
}

/// The hash at the front of `text`, which is a bare hash or a `sha256sum`
/// line: the hash, then the file's name.
fn sha256_in(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hex.to_ascii_lowercase())
}

/// A finished hash as lower-case hex.
pub fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The SHA-256 of bytes already in memory.
pub fn of_bytes(bytes: &[u8]) -> String {
    hex(Sha256::new_with_prefix(bytes))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::net::testing::serve;

    /// The hash of nothing at all, as every reference gives it.
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn expected(published: &Published) -> Result<String, String> {
        published.expected(&reqwest::blocking::Client::new())
    }

    #[test]
    fn a_hash_is_written_the_way_it_is_published() {
        assert_eq!(of_bytes(b""), EMPTY);
    }

    #[test]
    fn the_checksum_beside_an_asset_is_the_one_that_carries_its_name() {
        let assets = [
            ("a.tar.gz.sha256", "https://example.invalid/a"),
            ("b.tar.gz.sha256", "https://example.invalid/b"),
        ];
        let found = Published::of("b.tar.gz", None, assets.into_iter());
        assert_eq!(found.sidecar.as_deref(), Some("https://example.invalid/b"));
        let none = Published::of("c.tar.gz", None, assets.into_iter());
        assert_eq!(none, Published::default());
    }

    #[test]
    fn either_source_is_enough_and_both_have_to_agree() {
        let digest = Some(format!("sha256:{}", EMPTY.to_uppercase()));
        let line = || Some(serve(format!("{EMPTY} *file.zip\n").into_bytes()));
        for (digest, sidecar) in [
            (digest.clone(), None),
            (None, line()),
            (digest.clone(), line()),
        ] {
            let published = Published { digest, sidecar };
            assert_eq!(expected(&published).as_deref(), Ok(EMPTY));
        }
        let other = serve("0".repeat(64).into_bytes());
        let published = Published {
            digest,
            sidecar: Some(other),
        };
        assert!(expected(&published).unwrap_err().contains("two different"));
    }

    /// Nothing stated, a digest that is not one, and a `.sha256` that is an
    /// error page are all refusals.
    #[test]
    fn a_checksum_that_is_missing_or_does_not_read_is_a_refusal() {
        assert!(expected(&Published::default()).is_err());
        for digest in ["sha256:", "sha256:abcd", "sha512:abcd", "nonsense"] {
            let published = Published {
                digest: Some(digest.to_string()),
                sidecar: None,
            };
            assert!(expected(&published).is_err(), "{digest}");
        }
        let published = Published {
            digest: Some(format!("sha256:{EMPTY}")),
            sidecar: Some(serve(b"<html>not here</html>".to_vec())),
        };
        assert!(expected(&published).is_err());
    }
}
