//! DPAPI and file security on a real Windows PC: sealing, opening, owners and owner-only files in a scratch folder.
#![cfg(windows)]

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use vc_secret_file::{SEALED_PREFIX, Sid, is_sealed, restrict_to_owner, seal, unseal};

const PLAIN: &[u8] = b"client_id = \"a\"\nclient_secret = \"zq7Kx-hunter2-Wv9p\"\n";

/// `WRITE_DAC` and `WRITE_OWNER`, which [`restrict_to_owner`] needs, with `READ_CONTROL` for [`Sid::owner_of`].
const SECURITY_ACCESS: u32 = 0x0004_0000 | 0x0008_0000 | 0x0002_0000;
/// `GENERIC_READ | GENERIC_WRITE`.
const READ_WRITE: u32 = 0x8000_0000 | 0x4000_0000;

/// A folder under the OS's temporary folder, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vc_secret_file-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).expect("a scratch folder");
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create(path: &Path) -> File {
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .access_mode(READ_WRITE | SECURITY_ACCESS)
        .open(path)
        .expect("a new file")
}

#[test]
fn sealed_bytes_open_again_for_this_user() {
    let sealed = seal(PLAIN, "twitch-app").unwrap();
    assert!(is_sealed(&sealed));
    assert!(sealed.starts_with(&SEALED_PREFIX));
    assert!(
        !sealed.windows(7).any(|w| w == b"hunter2"),
        "the secret shows in the sealed bytes"
    );
    assert_eq!(&unseal(&sealed).unwrap()[..], PLAIN);
}

#[test]
fn each_seal_differs_and_an_empty_secret_seals() {
    let a = seal(PLAIN, "twitch-app").unwrap();
    let b = seal(PLAIN, "twitch-app").unwrap();
    assert_ne!(a, b, "DPAPI salts each blob");
    assert!(unseal(&seal(b"", "empty").unwrap()).unwrap().is_empty());
}

#[test]
fn a_changed_or_plain_blob_does_not_open() {
    let mut sealed = seal(PLAIN, "twitch-app").unwrap();
    let last = sealed.len() - 1;
    sealed[last] ^= 0x55;
    assert!(unseal(&sealed).is_err(), "a changed blob opened");
    assert!(unseal(PLAIN).is_err(), "plain bytes opened");
    assert!(!is_sealed(PLAIN));
}

#[test]
fn the_process_user_is_a_user_sid() {
    let me = Sid::of_process().unwrap();
    assert!(me.to_string().starts_with("S-1-5-"), "{me}");
    assert_eq!(me, Sid::of_process().unwrap());
}

#[test]
fn an_owner_only_file_is_owned_by_this_user_and_reads_back() {
    let s = Scratch::new();
    let path = s.path("twitch-app");
    let file = create(&path);
    restrict_to_owner(&file).unwrap();
    assert_eq!(Sid::owner_of(&file).unwrap(), Sid::of_process().unwrap());
    drop(file);
    fs::write(&path, b"sealed").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"sealed");
    let reopened = File::open(&path).unwrap();
    assert_eq!(
        Sid::owner_of(&reopened).unwrap(),
        Sid::of_process().unwrap()
    );
}

#[test]
fn a_file_opened_without_security_access_cannot_be_restricted() {
    let s = Scratch::new();
    let path = s.path("plain");
    fs::write(&path, b"x").unwrap();
    let read_only = File::open(&path).unwrap();
    assert!(restrict_to_owner(&read_only).is_err());
}
