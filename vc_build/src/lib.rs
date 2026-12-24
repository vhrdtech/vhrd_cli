//! The `--version` line of a CLI: `0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)`.
//!
//! Two parts, one crate, std only. In `build.rs`, [`emit`] asks git for the short SHA (`-dirty` when the tree has
//! changes) and the commit's own time, and hands both to the compiler. In the binary, [`build_info!`] reads them
//! back as an [`Info`], whose [`line`](Info::line) is what `--version` shows after the tool's name.
//!
//! ```toml
//! [dependencies]
//! vc_build = "0.3"
//!
//! [build-dependencies]
//! vc_build = "0.3"
//! ```
//!
//! ```ignore
//! // build.rs
//! fn main() {
//!     vc_build::emit();
//! }
//! ```
//!
//! ```ignore
//! // main.rs
//! println!("{}", vc_build::build_info!().line_named("tool")); // tool 0.3.1 (efc600d, commit ...)
//!
//! // or with clap, which puts the binary's name in front
//! #[derive(clap::Parser)]
//! #[command(version = vc_build::version!())]
//! struct Cli {}
//! ```
//!
//! The commit time, not the clock, so a rebuild of an unchanged commit gives the same output. Both git values
//! are `unknown` without git or outside a repository. A package from crates.io has no repository: its SHA comes from
//! the `.cargo_vcs_info.json` that cargo puts into it, and the line leaves the time out. The build script is worktree-safe: it watches the real
//! git directory's `HEAD` and index and the shared branch ref and `packed-refs`, so cargo rebuilds when a commit
//! is made and not otherwise.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Version, git SHA (short, `-dirty` when the tree has changes) and commit time (`3 Oct 2026 18:20 UTC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub version: &'static str,
    pub sha: &'static str,
    pub time: &'static str,
}

impl Info {
    /// `0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)`: what `--version` shows after the tool's name.
    ///
    /// ```
    /// let info = vc_build::Info { version: "0.3.1", sha: "efc600d", time: "26 Oct 2026 10:02 UTC" };
    /// assert_eq!(info.line(), "0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)");
    /// ```
    pub fn line(&self) -> String {
        format!("{} ({})", self.version, commit(self.sha, self.time))
    }

    /// The whole `--version` output: `tool 0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)`.
    ///
    /// ```
    /// let info = vc_build::Info { version: "0.3.1", sha: "efc600d", time: "26 Oct 2026 10:02 UTC" };
    /// assert_eq!(info.line_named("tool"), "tool 0.3.1 (efc600d, commit 26 Oct 2026 10:02 UTC)");
    /// ```
    pub fn line_named(&self, name: &str) -> String {
        format!("{name} {}", self.line())
    }
}

/// `efc600d, commit 26 Oct 2026 10:02 UTC`, or the SHA alone where the time is unknown.
fn commit(sha: &str, time: &str) -> String {
    if time == UNKNOWN {
        sha.to_string()
    } else {
        format!("{sha}, commit {time}")
    }
}

/// The calling package's build as an [`Info`]: `CARGO_PKG_VERSION` and the `VC_GIT_SHA` and `VC_COMMIT_TIME` that
/// [`emit`] set in this package's `build.rs`. Expanded where it is written, so the version is the binary's
/// package, not this crate's.
#[macro_export]
macro_rules! build_info {
    () => {
        $crate::Info {
            version: env!("CARGO_PKG_VERSION"),
            sha: env!("VC_GIT_SHA"),
            time: env!("VC_COMMIT_TIME"),
        }
    };
}

/// [`Info::line`] of the calling package as a `&'static str`, for clap's `#[command(version = vc_build::version!())]`,
/// which takes no `String`. Needs [`emit`] in the package's `build.rs`, as [`build_info!`] does.
#[macro_export]
macro_rules! version {
    () => {
        concat!(env!("CARGO_PKG_VERSION"), " (", env!("VC_COMMIT"), ")")
    };
}

/// Stands for what git cannot say.
const UNKNOWN: &str = "unknown";

/// The file that cargo puts into a package, with the commit it was made from.
const PACKAGED: &str = ".cargo_vcs_info.json";

/// The file that cargo leaves in the checkout of a git dependency or a `cargo install --git`, as git lists it.
const CARGO_MARK: &str = "?? .cargo-ok";

/// What git said about a checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitInfo {
    /// Short SHA, with `-dirty` when the tree has changes; `unknown` without git.
    pub sha: String,
    /// `3 Oct 2026 18:20 UTC`, the commit's own time; `unknown` without git.
    pub time: String,
    /// Files whose change should rebuild: only ones that exist, since cargo calls a build script with a missing
    /// watched file stale on every build.
    pub watch: Vec<PathBuf>,
}

/// Asks git about the checkout at `dir`. Never fails: anything git cannot say is `unknown`.
///
/// In an unpacked package the answer is the commit that cargo wrote into it, never that of a repository around it.
pub fn collect(dir: &Path) -> GitInfo {
    if let Ok(info) = std::fs::read_to_string(dir.join(PACKAGED)) {
        return GitInfo {
            sha: packaged_sha(&info).unwrap_or(UNKNOWN).to_string(),
            time: UNKNOWN.to_string(),
            watch: vec![dir.join(PACKAGED)],
        };
    }

    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let path = |p: String| -> PathBuf {
        let p = PathBuf::from(p);
        if p.is_absolute() { p } else { dir.join(p) }
    };

    let mut watch = Vec::new();
    if let Some(git_dir) = git(&["rev-parse", "--git-dir"]).map(path) {
        let common_dir = git(&["rev-parse", "--git-common-dir"])
            .map(path)
            .unwrap_or_else(|| git_dir.clone());
        watch.push(git_dir.join("HEAD"));
        watch.push(git_dir.join("index"));
        // HEAD is this worktree's own, but `ref: refs/heads/X` changes only on a checkout; a commit on X
        // rewrites the ref file in the common dir (or, once git packs it, packed-refs there).
        if let Ok(head) = std::fs::read_to_string(git_dir.join("HEAD"))
            && let Some(r) = head.trim().strip_prefix("ref: ")
        {
            watch.push(common_dir.join(r));
        }
        watch.push(common_dir.join("packed-refs"));
        watch.retain(|p| p.exists());
    }

    let sha = match git(&["rev-parse", "--short", "HEAD"]) {
        None => UNKNOWN.to_string(),
        Some(sha) => match git(&["status", "--porcelain"]) {
            Some(changes) if changes.lines().all(|l| l == CARGO_MARK) => sha,
            _ => format!("{sha}-dirty"),
        },
    };
    let time = git(&["log", "-1", "--format=%ct"])
        .and_then(|s| s.parse::<i64>().ok())
        .map_or_else(|| UNKNOWN.to_string(), format_time);
    GitInfo { sha, time, watch }
}

/// The first 7 digits of the `sha1` in a `.cargo_vcs_info.json`, read without a JSON crate.
fn packaged_sha(info: &str) -> Option<&str> {
    let (_, rest) = info.split_once("\"sha1\"")?;
    let sha = rest.split('"').nth(1)?;
    let is_sha = sha.len() >= 40 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    if is_sha { sha.get(..7) } else { None }
}

/// For `build.rs`: sets `VC_GIT_SHA`, `VC_COMMIT_TIME` and `VC_COMMIT` for [`build_info!`] and [`version!`] and tells cargo which git files
/// to watch. Runs git in the current directory, which cargo sets to the package's.
pub fn emit() {
    let info = collect(Path::new("."));
    for p in &info.watch {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    println!("cargo:rustc-env=VC_GIT_SHA={}", info.sha);
    println!("cargo:rustc-env=VC_COMMIT_TIME={}", info.time);
    println!(
        "cargo:rustc-env=VC_COMMIT={}",
        commit(&info.sha, &info.time)
    );
}

/// `3 Oct 2026 18:20 UTC` from Unix seconds, without a date crate.
///
/// ```
/// assert_eq!(vc_build::format_time(0), "1 Jan 1970 00:00 UTC");
/// ```
pub fn format_time(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let (year, month, day) = civil_date(days);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{day} {} {year} {:02}:{:02} UTC",
        MONTHS[usize::from(month - 1)],
        rest / 3600,
        rest % 3600 / 60
    )
}

/// The civil date `(year, month, day)` of a day counted from 1970-01-01 (Howard Hinnant's algorithm).
///
/// ```
/// assert_eq!(vc_build::civil_date(0), (1970, 1, 1));
/// assert_eq!(vc_build::civil_date(20_772), (2026, 11, 15));
/// ```
pub fn civil_date(days: i64) -> (i64, u8, u8) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    // day is 1..=31 and month 1..=12 by the algorithm
    (year, month as u8, day as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(format_time(0), "1 Jan 1970 00:00 UTC");
        assert_eq!(format_time(951_782_400), "29 Feb 2000 00:00 UTC");
        assert_eq!(format_time(1_791_021_720), "3 Oct 2026 10:02 UTC");
        assert_eq!(format_time(-1), "31 Dec 1969 23:59 UTC");
    }

    #[test]
    fn packaged_shas() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let info = format!(
            "{{\n  \"git\": {{\n    \"sha1\": \"{sha}\"\n  }},\n  \"path_in_vcs\": \"\"\n}}"
        );
        assert_eq!(packaged_sha(&info), Some("0123456"));
        assert_eq!(packaged_sha("{ \"git\": { \"sha1\": \"no sha\" } }"), None);
        assert_eq!(packaged_sha("{ \"path_in_vcs\": \"sha1\" }"), None);
        assert_eq!(packaged_sha(""), None);
    }

    #[test]
    fn lines() {
        let info = Info {
            version: "0.4.2",
            sha: "a1b2c3d-dirty",
            time: "3 Oct 2026 18:20 UTC",
        };
        assert_eq!(
            info.line(),
            "0.4.2 (a1b2c3d-dirty, commit 3 Oct 2026 18:20 UTC)"
        );
        assert_eq!(
            info.line_named("tool"),
            "tool 0.4.2 (a1b2c3d-dirty, commit 3 Oct 2026 18:20 UTC)"
        );
    }
}
