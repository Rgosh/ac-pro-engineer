//! Fetching a newer bridge from its release page.
//!
//! The bridge is the one piece of this that a user cannot rebuild: it is a
//! Windows binary, and cross-building it needs a mingw toolchain that a Linux
//! machine will not have unless someone installed it on purpose. So when
//! [`crate::overlay::bridge::status`] reports a bridge that cannot serve this
//! build's frames, the useful next step is not "rebuild it" — it is "fetch the
//! one that was published alongside this release".
//!
//! Deliberately separate from [`crate::updater`], which replaces the running
//! application. This downloads one auxiliary file and never touches the
//! executable, so it needs little of that machinery — only the swap itself.
//!
//! The downloaded file is verified before it replaces anything. Its SHA-256 has
//! to be the one the release states — see [`crate::checksum`], which also says
//! what that does not prove — and then the marker the
//! bridge compiles into itself has to be there and has to say the version the
//! release page promised. A truncated download, an HTML error page saved under
//! an `.exe` name, or an asset from another project all fail that check, and
//! the bridge already in place is left alone.

use crate::checksum::{self, Published};
use crate::overlay::bridge::{BRIDGE_EXE, version_in_bytes};
use crate::overlay::frame::OVERLAY_MMF_NAME;
use serde::Deserialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::info;

const GITHUB_OWNER: &str = "Rgosh";
// **The bridge's own repository, not this one.** It used to be a crate in
// this workspace and shipped in this project's releases; it is its own
// project now, which is why the asset is looked for over there.
const GITHUB_REPO: &str = "wineshm";

/// Long enough for a slow connection, short enough that a launcher card does
/// not appear to have hung.
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);

/// The most the release feed is read to, and the most a bridge is when the
/// feed did not give its size — it is under half a megabyte.
const FEED_CAP: u64 = 16 << 20;
const BRIDGE_CAP: u64 = 64 << 20;

/// A published bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteBridge {
    /// The release tag, without its `v`.
    pub version: String,
    pub url: String,
    pub size: u64,
    /// Whether the asset is the `.exe` or a `.zip` around it.
    pub delivery: Delivery,
    /// What the release states the asset's SHA-256 to be.
    pub checksum: Published,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Compare two versions the way the release page numbers them.
///
/// `Greater` means `a` is newer. A prerelease suffix is dropped rather than
/// ordered: this decides whether to offer a download, and "0.4.0-beta.1 is
/// older than 0.4.0" is not a distinction worth a wrong answer here.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> (u32, u32, u32) {
        let s = s.trim().trim_start_matches('v');
        let s = s.split('-').next().unwrap_or(s);
        let mut parts = s.split('.');
        let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        (major, minor, patch)
    };
    parse(a).cmp(&parse(b))
}

/// Whether `remote` is worth downloading over `local`.
///
/// `None` for `local` — a bridge with no marker, so built before this check
/// existed — counts as worth replacing. That is the whole population this is
/// for.
pub fn is_worth_fetching(remote: &str, local: Option<&str>) -> bool {
    match local {
        None => true,
        Some(local) => compare_versions(remote, local) == std::cmp::Ordering::Greater,
    }
}

/// Whether fetching `remote` improves on `local` for a build that needs the
/// bridge `wanted`.
///
/// [`is_worth_fetching`] answers "is the remote newer", which is the wrong
/// question. What matters is whether the bridge on this machine is the one
/// built for the application running it: a v0.3.4 bridge under a v0.3.5
/// application maps too few bytes and the panel waits forever, and "the newest
/// published is also v0.3.4" is not a reason to leave it there — it is a reason
/// to say that no bridge for this release has been published yet.
pub fn should_fetch(remote: &str, local: Option<&str>, wanted: &str) -> bool {
    match local {
        // Nothing here, or something built before the version marker existed.
        None => true,
        // Already the same file.
        Some(local) if local == remote => false,
        // Already the application's own bridge. Something newer existing does
        // not make this one wrong, and replacing it cannot help.
        Some(local) if local == wanted => false,
        // Worth it when it is the application's own version, and otherwise
        // only when it is actually newer than what is here.
        Some(local) => {
            remote == wanted || compare_versions(remote, local) == std::cmp::Ordering::Greater
        }
    }
}

/// How a release delivers the bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The `.exe` itself, as the hand-made releases up to v0.2.2 published it.
    Executable,
    /// A `.zip` with the `.exe` inside, which is what `dist` produces and what
    /// every release since v0.3.0 actually carries.
    Zip,
}

/// Is this asset the bridge, and how does it deliver it?
///
/// Matched by stem rather than by exact name: the release page has published
/// it as a bare `.exe` and as a `-x86_64-pc-windows-gnu.zip`, and an exact
/// match on either one silently finds nothing on releases that used the other
/// — which presents as "no update available" for ever rather than as an
/// error.
///
/// Checksums, installers and dist's own `-update` artifacts carry the same
/// stem and are not the bridge.
fn classify_asset(name: &str) -> Option<Delivery> {
    let lower = name.to_ascii_lowercase();
    // The stem of the binary this program looks for, without its extension —
    // so the two cannot drift apart.
    let stem = super::bridge::BRIDGE_EXE.trim_end_matches(".exe");
    if !lower.contains(stem) {
        return None;
    }
    if lower.ends_with(".sha256") || lower.contains("installer") {
        return None;
    }
    if lower.ends_with(".exe") {
        return Some(Delivery::Executable);
    }
    if lower.ends_with(".zip") {
        return Some(Delivery::Zip);
    }
    None
}

/// Say what actually went wrong, rather than repeating the status line.
///
/// GitHub answers a spent rate limit with **403 Forbidden**, which reads as a
/// permission problem and sends people looking for a token they do not need.
/// The allowance is sixty requests an hour per address for an unauthenticated
/// caller, and this application spends two of them on every start — the update
/// check and this one — so thirty launches in an hour is enough to hit it,
/// which is an ordinary afternoon of testing. The headers say so plainly, so
/// the message should too.
fn describe_failure(response: &reqwest::blocking::Response) -> String {
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
    };

    let spent = header("x-ratelimit-remaining") == Some(0);
    if spent {
        let minutes = header("x-ratelimit-reset")
            .and_then(|reset| {
                std::time::UNIX_EPOCH
                    .checked_add(std::time::Duration::from_secs(reset))
                    .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|since| since.as_secs())
            })
            .and_then(|reset| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()
                    .map(|now| reset.saturating_sub(now.as_secs()))
            })
            .map(|seconds| seconds.div_ceil(60));

        return match minutes {
            Some(minutes) if minutes > 0 => format!(
                "GitHub's hourly limit for this address is used up; it resets in \
                 about {minutes} min. Nothing is wrong with the application."
            ),
            _ => "GitHub's hourly limit for this address is used up; try again shortly. \
                  Nothing is wrong with the application."
                .to_string(),
        };
    }

    format!("GitHub answered {}", response.status())
}

/// The newest published bridge.
///
/// Walks every release rather than asking for `releases/latest`, because the
/// bridge is not republished with every application release — the newest
/// release that *ships one* is the answer, and it is not always the newest
/// release. Drafts and prereleases are skipped.
pub fn latest_published() -> Result<RemoteBridge, String> {
    published_bridges()?
        .into_iter()
        .next()
        .ok_or_else(|| format!("no release of {GITHUB_OWNER}/{GITHUB_REPO} publishes {BRIDGE_EXE}"))
}

/// The bridge to fetch, where `wanted` is the one this build was made with.
///
/// **`wanted` is [`BRIDGE_VERSION`](super::bridge::BRIDGE_VERSION), never the
/// application's own version.** The two are numbered apart since the bridge
/// became its own project, and application 0.6.0 asking for "0.6.0" was handed
/// the bridge of that number, which is older than the 0.7.0 it needs — and was
/// then offered it again for ever.
///
/// **The release's own bridge first**, and only then the newest one there is.
/// The two are not usually the same thing: the bridge is not republished with
/// every release, so "newest published" is often older than the application
/// asking — and picking it produced the worst possible answer, "the bridge
/// here is v0.3.4 and the newest published is v0.3.4 — nothing to fetch", on a
/// machine where the panel could not work *because* the bridge was v0.3.4.
///
/// A bridge from the same release as the application is the one guaranteed to
/// map the frame this build writes. Anything else is a guess that happens to
/// be right most of the time.
pub fn best_for(wanted: &str) -> Result<RemoteBridge, String> {
    let published = published_bridges()?;
    if let Some(exact) = published.iter().find(|bridge| bridge.version == wanted) {
        return Ok(exact.clone());
    }
    published
        .into_iter()
        .next()
        .ok_or_else(|| format!("no release of {GITHUB_OWNER}/{GITHUB_REPO} publishes {BRIDGE_EXE}"))
}

/// Every published bridge, newest release first.
pub fn published_bridges() -> Result<Vec<RemoteBridge>, String> {
    let url = format!("https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases");
    info!("Looking for a published bridge at {url}");

    // Off the caller's thread: this is reached both from a background thread
    // and straight from the terminal's key handler, and `reqwest::blocking`
    // panics on the second if the caller is inside an async runtime. See
    // `crate::net`.
    let releases: Vec<GitHubRelease> = crate::net::off_runtime(|| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("AC-Pro-Engineer-Bridge-Check")
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|e| format!("could not build an HTTP client: {e}"))?;

        let response = client
            .get(&url)
            .send()
            .map_err(|e| format!("could not reach GitHub: {e}"))?;

        if !response.status().is_success() {
            return Err(describe_failure(&response));
        }

        crate::net::read_capped(response, FEED_CAP)
            .and_then(|body| serde_json::from_slice(&body).map_err(|e| e.to_string()))
            .map_err(|e| format!("could not read GitHub's answer: {e}"))
    })?;
    Ok(bridges_in(releases))
}

/// The bridges among `releases`, newest first.
fn bridges_in(releases: Vec<GitHubRelease>) -> Vec<RemoteBridge> {
    let mut found: Vec<RemoteBridge> = Vec::new();
    for release in releases {
        if release.draft || release.prerelease {
            continue;
        }
        let version = release.tag_name.trim_start_matches('v').to_string();
        // Prefer the zip: it is what dist publishes, and a release carrying
        // both is one where the loose .exe is the older artifact.
        let mut best: Option<(Delivery, &GitHubAsset)> = None;
        for asset in &release.assets {
            let Some(delivery) = classify_asset(&asset.name) else {
                continue;
            };
            if delivery == Delivery::Zip || best.is_none() {
                best = Some((delivery, asset));
            }
        }
        if let Some((delivery, asset)) = best {
            found.push(RemoteBridge {
                version: version.clone(),
                url: asset.browser_download_url.clone(),
                size: asset.size,
                delivery,
                checksum: Published::of(
                    &asset.name,
                    asset.digest.as_deref(),
                    release
                        .assets
                        .iter()
                        .map(|a| (a.name.as_str(), a.browser_download_url.as_str())),
                ),
            });
        }
    }

    found.sort_by(|a, b| compare_versions(&b.version, &a.version));
    found
}

/// Download `remote` and put it at `destination`.
///
/// Written beside the destination and renamed into place, so a failed download
/// cannot leave half a bridge where a working one was. The previous bridge is
/// kept as `<name>.previous` — replacing the only copy of a binary the user
/// cannot rebuild is not a thing to do without a way back.
pub fn download_to(remote: &RemoteBridge, destination: &Path) -> Result<PathBuf, String> {
    // Same reason as above: `[B]` on the launcher's overlay card calls this
    // one keystroke after `latest_published`, from the same thread.
    let bytes: Vec<u8> = crate::net::off_runtime(|| {
        let client = reqwest::blocking::Client::builder()
            .user_agent("AC-Pro-Engineer-Bridge-Check")
            .timeout(HTTP_TIMEOUT)
            .build()
            .map_err(|e| format!("could not build an HTTP client: {e}"))?;

        // Before the download, so a release that states nothing costs nothing.
        let expected = remote.checksum.expected(&client)?;

        let response = client
            .get(&remote.url)
            .send()
            .map_err(|e| format!("could not reach GitHub: {e}"))?;

        if !response.status().is_success() {
            return Err(format!("download answered {}", response.status()));
        }

        let cap = match remote.size {
            0 => BRIDGE_CAP,
            size => size,
        };
        let bytes = crate::net::read_capped(response, cap)?;
        let actual = checksum::of_bytes(&bytes);
        if actual != expected {
            return Err(format!(
                "the download is not the published file: its SHA-256 is {actual} and the \
                 release states {expected}"
            ));
        }
        Ok(bytes)
    })?;

    let bytes = match remote.delivery {
        Delivery::Executable => bytes,
        Delivery::Zip => unzip_bridge(&bytes)?,
    };

    verify(&bytes, &remote.version)?;

    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("could not create {}: {e}", parent.display()))?;

    let staged = destination.with_extension("exe.part");
    {
        let mut file = std::fs::File::create(&staged)
            .map_err(|e| format!("could not create {}: {e}", staged.display()))?;
        file.write_all(&bytes)
            .map_err(|e| format!("could not write {}: {e}", staged.display()))?;
    }

    // Flushed, made executable — Wine runs it, but a Linux user will reach for
    // it from a shell first — and the one that was there put back if the new
    // one cannot take its place.
    let kept = destination.with_extension("exe.previous");
    crate::updater::swap_in(&staged, destination, &kept).map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        format!("could not put the bridge at {}: {e}", destination.display())
    })?;

    info!(
        "Fetched the bridge {} into {}",
        remote.version,
        destination.display()
    );
    Ok(destination.to_path_buf())
}

/// Pull the bridge out of a release zip.
///
/// dist's zip carries the binary beside a README, a LICENSE and a CHANGELOG, so
/// the entry is found by name rather than by taking the first one.
fn unzip_bridge(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let reader = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| format!("the download is not a zip: {e}"))?;

    let index = (0..archive.len()).find(|index| {
        archive
            .by_index(*index)
            .ok()
            .and_then(|entry| {
                entry
                    .enclosed_name()
                    .and_then(|path| path.file_name().map(|n| n.to_ascii_lowercase()))
            })
            .is_some_and(|name| name == BRIDGE_EXE)
    });

    let Some(index) = index else {
        return Err(format!("the release zip has no {BRIDGE_EXE} in it"));
    };

    let mut entry = archive
        .by_index(index)
        .map_err(|e| format!("could not open {BRIDGE_EXE} inside the zip: {e}"))?;
    let mut out = Vec::new();
    entry
        .read_to_end(&mut out)
        .map_err(|e| format!("could not unpack {BRIDGE_EXE}: {e}"))?;
    Ok(out)
}

/// Is this really a bridge that can serve this application's overlay?
///
/// Three checks, each catching something the others do not:
///
/// 1. **A PE header.** A rate-limit page, a redirect body and an error JSON all
///    arrive happily under an `.exe` name.
/// 2. **That it can carry the overlay at all.** There are two ways a bridge
///    can, and only one of them leaves a trace in the binary.
///
///    The old `shm-bridge` held a hardcoded list of names, so the overlay's
///    name was *in* it — and a build from before the overlay existed mapped
///    AC's four `acpmf_*` pages and nothing else. It ran, it announced nothing
///    wrong, and the panel waited forever. Every release up to and including
///    v0.3.3 published exactly that: v0.3.3 was tagged eleven minutes before
///    the commit that taught the bridge about the overlay.
///
///    `wineshm` is told which names to publish — `--page NAME:SIZE` — and
///    [`super::bridge::how_to_start`] passes the overlay among them. So it
///    carries none of those names and never will, and scanning it for one
///    refuses a bridge that works. **This is what the refusal in front of
///    somebody was**: the check belonged to the bridge that hardcoded a list
///    and was being applied to the bridge that does not.
///
///    So: a binary that says it is a `wineshm` is one that takes its names at
///    runtime and is accepted; anything else still has to carry the name.
/// 3. **The version marker**, when the binary has one. Bridges from before it
///    existed do not, and cannot be made to, so its absence is not fatal — but
///    when it is there it has to agree with the tag, which catches an asset
///    built from the wrong commit.
fn verify(bytes: &[u8], expected_version: &str) -> Result<(), String> {
    if !bytes.starts_with(b"MZ") {
        return Err("what arrived is not a Windows executable".to_string());
    }

    let takes_names_at_runtime = version_in_bytes(bytes).is_some();
    if !takes_names_at_runtime && !contains(bytes, OVERLAY_MMF_NAME.as_bytes()) {
        return Err(format!(
            "the bridge {expected_version} does not know about the overlay mapping \
             ({OVERLAY_MMF_NAME}) and cannot be told about one either — it maps AC's own \
             pages and nothing else, so the panel would never appear. Build one from the \
             wineshm checkout instead: cargo build --release --target x86_64-pc-windows-gnu"
        ));
    }

    match version_in_bytes(bytes) {
        Some(found) if found == expected_version.trim_start_matches('v') => Ok(()),
        Some(found) => Err(format!(
            "the download says it is the bridge {found}, the release said {expected_version}"
        )),
        // No marker, but it does carry the mapping name — so it is a bridge that
        // knows about the overlay, from before the marker was added. Allowed:
        // refusing it would rule out the only published bridges that work.
        None => Ok(()),
    }
}

/// Is `needle` anywhere in `haystack`?
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `[B]` key, from the context it is actually pressed in.
    ///
    /// `crate::net`'s own test proves the mechanism offline; this proves the
    /// real call path, so it reaches GitHub and is ignored by default. Run it
    /// when touching this module:
    ///
    /// ```text
    /// cargo test -p ac_core -- --ignored survives_being_called
    /// ```
    ///
    /// It asserts nothing about the answer — offline, rate-limited and "no
    /// release publishes a bridge" are all legitimate. Returning at all rather
    /// than killing the process is the assertion.
    #[test]
    #[ignore = "reaches GitHub"]
    fn the_check_survives_being_called_from_inside_a_runtime() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("build a runtime");

        let answer = runtime.block_on(async { latest_published() });
        println!("latest_published() said: {answer:?}");
    }

    #[test]
    fn versions_order_the_way_the_release_page_numbers_them() {
        use std::cmp::Ordering;
        assert_eq!(compare_versions("0.3.4", "0.3.3"), Ordering::Greater);
        assert_eq!(compare_versions("v0.4.0", "0.3.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.3.3", "0.3.3"), Ordering::Equal);
        assert_eq!(compare_versions("0.3.3", "0.10.0"), Ordering::Less);
        // A prerelease suffix is dropped rather than ordered.
        assert_eq!(compare_versions("0.4.0-beta.1", "0.4.0"), Ordering::Equal);
    }

    /// The population this exists for: a bridge built before it carried a
    /// version at all.
    #[test]
    fn a_bridge_with_no_marker_is_always_worth_replacing() {
        assert!(is_worth_fetching("0.3.3", None));
    }

    /// The decision that matters is "is this the bridge for the application
    /// running", not "is it newer". The middle case is the one this branch
    /// exists for, and the one that used to leave a driver stuck.
    #[test]
    fn the_bridge_for_this_release_is_the_one_worth_having() {
        // Nothing here at all, or something older than the marker.
        assert!(should_fetch("0.3.5", None, "0.3.5"));

        // The application's own bridge is published and this machine has an
        // older one: take it, even though it is only one patch apart.
        assert!(should_fetch("0.3.5", Some("0.3.4"), "0.3.5"));

        // The application's own bridge is *not* published, and the newest is
        // the same one already here. Nothing to fetch — and the caller has to
        // say so as "none published for this release", not "you are up to
        // date", because the panel does not work in this state.
        assert!(!should_fetch("0.3.4", Some("0.3.4"), "0.3.5"));

        // Already the application's own bridge. Something newer existing does
        // not make this one wrong.
        assert!(!should_fetch("0.3.6", Some("0.3.5"), "0.3.5"));

        // Neither matches the application, so fall back to newer-is-better.
        assert!(should_fetch("0.3.4", Some("0.3.3"), "0.3.5"));
        assert!(!should_fetch("0.3.2", Some("0.3.3"), "0.3.5"));
    }

    /// 0.6.0 of the application needs 0.7.0 of the bridge, and a bridge 0.6.0
    /// is published too. It must be replaced, not taken for a match.
    #[test]
    fn a_bridge_numbered_like_the_application_is_not_its_bridge() {
        assert!(should_fetch("0.7.0", Some("0.6.0"), "0.7.0"));
        assert!(!should_fetch("0.7.0", Some("0.7.0"), "0.7.0"));
        // Fetching is asked for by the bridge's number everywhere.
        for source in [
            include_str!("../readiness.rs"),
            include_str!("bridge.rs"),
            include_str!("../../../tui/src/lib.rs"),
        ] {
            assert!(!source.contains("best_for(crate::updater"));
            assert!(!source.contains("wanted = ac_core::updater::CURRENT_VERSION"));
            assert!(!source.contains("candidate_executables(), crate::updater"));
        }
    }

    #[test]
    fn only_a_newer_bridge_is_worth_fetching() {
        assert!(is_worth_fetching("0.3.4", Some("0.3.3")));
        assert!(!is_worth_fetching("0.3.3", Some("0.3.3")));
        assert!(!is_worth_fetching("0.3.2", Some("0.3.3")));
    }

    /// The names the release page has actually used. `wineshm.exe` is the
    /// hand-made form up to v0.2.2; everything since dist took over is the
    /// windows-gnu zip, and matching only the `.exe` found nothing newer than
    /// v0.2.2 — which would have been offered as an update.
    #[test]
    fn the_bridge_asset_is_recognised_however_the_release_named_it() {
        assert_eq!(
            classify_asset("wineshm-x86_64-pc-windows-gnu.zip"),
            Some(Delivery::Zip),
            "this is the name every release since v0.3.0 actually publishes"
        );
        assert_eq!(classify_asset("wineshm.exe"), Some(Delivery::Executable));
        assert_eq!(classify_asset("WineSHM.EXE"), Some(Delivery::Executable));

        // Same stem, not the bridge.
        assert_eq!(
            classify_asset("wineshm-x86_64-pc-windows-gnu.zip.sha256"),
            None
        );
        assert_eq!(classify_asset("wineshm-installer.ps1"), None);
        assert_eq!(classify_asset("wineshm-installer.sh"), None);
        assert_eq!(classify_asset("ac_tui-x86_64-pc-windows-gnu.zip"), None);
        assert_eq!(classify_asset("ac_pro_engineer.exe"), None);
    }

    /// A plausible bridge: a PE that knows the overlay mapping's name.
    fn fake_bridge(version: Option<&str>) -> Vec<u8> {
        let mut bytes = b"MZ".to_vec();
        bytes.extend_from_slice(&[0u8; 512]);
        bytes.extend_from_slice(OVERLAY_MMF_NAME.as_bytes());
        if let Some(version) = version {
            bytes.extend_from_slice(
                format!(
                    "{}{version};",
                    crate::overlay::bridge::VERSION_MARKER_PREFIX
                )
                .as_bytes(),
            );
        }
        bytes.extend_from_slice(&[0u8; 512]);
        bytes
    }

    /// **The checksum decides before the marker does**: a file that says it is
    /// the right bridge and is not the published one leaves the old in place.
    #[test]
    fn only_the_published_bridge_replaces_the_one_here() {
        let dir = std::env::temp_dir().join(format!("rgpe_bridge_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create a folder");
        let destination = dir.join(BRIDGE_EXE);
        std::fs::write(&destination, "the old one").expect("write");

        let published = fake_bridge(Some("0.7.0"));
        let mut swapped = published.clone();
        swapped.push(1);
        let stated = Published {
            digest: Some(format!("sha256:{}", checksum::of_bytes(&published))),
            sidecar: None,
        };
        let remote = |body: &[u8], checksum: &Published| RemoteBridge {
            version: "0.7.0".to_string(),
            url: crate::net::testing::serve(body.to_vec()),
            size: body.len() as u64,
            delivery: Delivery::Executable,
            checksum: checksum.clone(),
        };

        for refused in [
            remote(&swapped, &stated),
            remote(&published, &Published::default()),
        ] {
            assert!(download_to(&refused, &destination).is_err());
            assert_eq!(std::fs::read(&destination).expect("read"), b"the old one");
        }

        download_to(&remote(&published, &stated), &destination).expect("the published one");
        assert_eq!(std::fs::read(&destination).expect("read"), published);
        let kept = std::fs::read(dir.join("wineshm.exe.previous")).expect("kept");
        assert_eq!(kept, b"the old one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_published_bridge_carries_the_digest_github_gives_it() {
        let releases = serde_json::from_str(
            r#"[{"tag_name": "v0.7.0", "assets": [
                {"name": "wineshm.exe", "size": 3, "digest": "sha256:abc",
                 "browser_download_url": "https://example.invalid/wineshm.exe"}
            ]}]"#,
        )
        .expect("the feed's shape");
        let found = bridges_in(releases);
        let digest = found.first().and_then(|b| b.checksum.digest.as_deref());
        assert_eq!(digest, Some("sha256:abc"));
    }

    #[test]
    fn a_real_bridge_passes_verification() {
        assert!(verify(&fake_bridge(Some("0.3.3")), "0.3.3").is_ok());
        // The tag carries a `v`; the marker does not.
        assert!(verify(&fake_bridge(Some("0.3.3")), "v0.3.3").is_ok());
    }

    /// The bug this whole module exists for, in the form it actually shipped:
    /// v0.3.3 was tagged eleven minutes before the commit that taught the
    /// bridge about the overlay, so the published binary maps AC's four pages
    /// and nothing else. It runs, it reports no error, and the panel waits
    /// forever. Installing one of those over a working bridge must not happen.
    #[test]
    fn a_bridge_that_does_not_know_the_overlay_is_refused() {
        let mut ancient = b"MZ".to_vec();
        ancient.extend_from_slice(&[0u8; 256]);
        ancient.extend_from_slice(b"acpmf_crewchiefacpmf_staticacpmf_physicsacpmf_graphics");
        ancient.extend_from_slice(&[0u8; 256]);

        let error = verify(&ancient, "0.3.3").expect_err("a pre-overlay bridge is not usable");
        assert!(
            error.contains(OVERLAY_MMF_NAME),
            "the refusal has to name what is missing: {error}"
        );
    }

    /// **A bridge that is told its pages carries none of their names.**
    ///
    /// This is the refusal that was in front of somebody: `wineshm` takes
    /// `--page NAME:SIZE` and `bridge::how_to_start` passes the overlay among
    /// them, so scanning its binary for the overlay's name finds nothing and
    /// never will. The check belonged to the bridge that hardcoded a list, and
    /// applied to this one it refused a bridge that works — with a message
    /// telling somebody to go and build it by hand.
    #[test]
    fn a_bridge_that_takes_its_pages_as_arguments_is_accepted() {
        let mut told = b"MZ".to_vec();
        told.extend_from_slice(&[0u8; 256]);
        // No overlay name anywhere in it — that is the whole point.
        told.extend_from_slice(b"--page NAME:SIZE");
        told.extend_from_slice(
            format!("{}0.6.1;", crate::overlay::bridge::VERSION_MARKER_PREFIX).as_bytes(),
        );

        assert!(!contains(&told, OVERLAY_MMF_NAME.as_bytes()));
        assert_eq!(
            verify(&told, "0.6.1"),
            Ok(()),
            "a bridge that is told its pages must not be refused for not naming one"
        );
    }

    /// A bridge that knows the overlay but predates the version marker is the
    /// newest thing that works today. Refusing it would leave nothing to fetch.
    #[test]
    fn a_bridge_without_a_marker_but_with_the_mapping_is_accepted() {
        assert!(verify(&fake_bridge(None), "0.3.4").is_ok());
    }

    /// dist publishes a zip with the binary beside a README, a LICENSE and a
    /// CHANGELOG, so the entry has to be found by name.
    #[test]
    fn the_bridge_is_found_inside_a_release_zip() {
        use std::io::Write;

        let mut buffer = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buffer));
            let options = zip::write::SimpleFileOptions::default();
            for (name, body) in [
                ("README.md", b"not the bridge".to_vec()),
                ("LICENSE", b"nor this".to_vec()),
                ("wineshm.exe", fake_bridge(Some("0.3.4"))),
            ] {
                zip.start_file(name, options).expect("zip entry");
                zip.write_all(&body).expect("zip write");
            }
            zip.finish().expect("finish zip");
        }

        let extracted = unzip_bridge(&buffer).expect("the zip carries a bridge");
        assert!(extracted.starts_with(b"MZ"));
        assert!(verify(&extracted, "0.3.4").is_ok());
    }

    #[test]
    fn a_zip_without_a_bridge_in_it_is_refused() {
        use std::io::Write;

        let mut buffer = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buffer));
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("README.md", options).expect("zip entry");
            zip.write_all(b"nothing here").expect("zip write");
            zip.finish().expect("finish zip");
        }

        let error = unzip_bridge(&buffer).expect_err("no bridge inside");
        assert!(error.contains(BRIDGE_EXE), "{error}");
    }

    /// The failure this is really guarding: GitHub answering with something
    /// that is not the asset at all — a rate-limit page, a redirect body.
    #[test]
    fn an_html_page_saved_under_an_exe_name_is_refused() {
        let page = b"<!doctype html><title>Rate limited</title>".to_vec();
        let error = verify(&page, "0.3.3").expect_err("HTML is not a bridge");
        assert!(error.contains("not a Windows executable"), "{error}");
    }

    #[test]
    fn an_asset_built_from_the_wrong_commit_is_refused() {
        let error = verify(&fake_bridge(Some("0.2.0")), "0.3.3").expect_err("versions disagree");
        assert!(
            error.contains("0.2.0") && error.contains("0.3.3"),
            "{error}"
        );
    }

    /// A truncated download keeps its `MZ` header and loses everything after
    /// it, so the mapping-name check is what catches a transfer that broke off.
    #[test]
    fn a_truncated_download_is_refused() {
        let mut truncated = fake_bridge(Some("0.3.3"));
        truncated.truncate(64);
        let error = verify(&truncated, "0.3.3").expect_err("half a bridge is not a bridge");
        assert!(error.contains(OVERLAY_MMF_NAME), "{error}");
    }

    /// The bridge this checkout builds is the reference for every check above,
    /// so run them against it where it exists rather than only against bytes
    /// made up in this file.
    ///
    /// Skipped without a cross-build, as the marker test in `bridge` is.
    #[test]
    fn the_bridge_this_checkout_builds_passes_verification() {
        // **Both checkouts.** The bridge moved to a repository of its own and
        // this went on looking only beside this one, so it skipped silently on
        // every machine — which is why the refusal it exists to prevent
        // reached somebody.
        let here = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
        let places = [
            here.join("target/x86_64-pc-windows-gnu/release")
                .join(BRIDGE_EXE),
            here.join("../wineshm/target/x86_64-pc-windows-gnu/release")
                .join(BRIDGE_EXE),
        ];

        let Some((built, bytes)) = places
            .iter()
            .find_map(|at| std::fs::read(at).ok().map(|bytes| (at, bytes)))
        else {
            eprintln!("no cross-built {BRIDGE_EXE}; skipping");
            return;
        };
        eprintln!("checking {}", built.display());

        // **The bridge's version, not this application's.** They moved
        // together while the bridge was a crate in this workspace; it has its
        // own repository and its own release cycle now, and comparing the
        // built bridge against `ac_core`'s number was a test that could only
        // pass by coincidence.
        assert_eq!(
            verify(&bytes, super::super::bridge::BRIDGE_VERSION),
            Ok(()),
            "the bridge this checkout builds must be one this would install"
        );
    }
}
