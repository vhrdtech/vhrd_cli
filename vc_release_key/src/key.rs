//! The text of a secret key file, and the key in it.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use minisign::{SecretKey, SecretKeyBox};
use vc_prompt::{Person, Zeroizing, password};
use vc_steps::Step;

use crate::error::KeyError;

/// The largest key file that is read. One of minisign has about 300 bytes; keys of newer schemes are far larger.
pub const KEY_LEN_MAX_BYTES: usize = 256 * 1024;

/// The text of a secret key file, still encrypted, wiped from memory when it is dropped.
pub struct KeyText {
    text: Zeroizing<String>,
    from: String,
}

impl KeyText {
    /// The key file at `path`.
    ///
    /// # Errors
    ///
    /// When it cannot be read or is no text of at most [`KEY_LEN_MAX_BYTES`].
    pub fn from_file(path: &Path) -> Result<Self, KeyError> {
        let from = path.display().to_string();
        match File::open(path) {
            Ok(file) => Self::from_reader(file, from),
            Err(source) => Err(KeyError::Read { from, source }),
        }
    }

    /// The key file that `reader` gives, up to its end, such as a pipe. `from` names it in errors.
    ///
    /// # Errors
    ///
    /// As for [`KeyText::from_file`].
    pub fn from_reader(reader: impl Read, from: impl Into<String>) -> Result<Self, KeyError> {
        let from = from.into();
        match read_bounded(reader) {
            Ok(bytes) => Self::from_bytes(&bytes, from),
            Err(source) => Err(KeyError::Read { from, source }),
        }
    }

    pub(crate) fn from_bytes(bytes: &[u8], from: String) -> Result<Self, KeyError> {
        let text = std::str::from_utf8(bytes).ok();
        match text.filter(|text| !text.is_empty() && text.len() <= KEY_LEN_MAX_BYTES) {
            Some(text) => Ok(Self {
                text: Zeroizing::new(text.to_owned()),
                from,
            }),
            None => Err(KeyError::NoKeyFile { from }),
        }
    }

    /// The text itself, for a key that is not of minisign.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Opens the key with `password`; `None` when that is wrong. This takes a while, on purpose.
    ///
    /// # Errors
    ///
    /// [`KeyError::Open`] for a key that is damaged or not encrypted.
    pub fn open(&self, mut password: Zeroizing<String>) -> Result<Option<SecretKey>, KeyError> {
        // moved, not copied: minisign wipes the password it is given
        let password = std::mem::take(&mut *password);
        let opened = SecretKeyBox::from_string(&self.text)
            .and_then(|sealed| sealed.into_secret_key(Some(password)));
        match opened {
            Ok(key) => Ok(Some(key)),
            // of the same kind as the error for a damaged key
            Err(e) if e.to_string().contains("Wrong password") => Ok(None),
            Err(source) => Err(KeyError::Open {
                from: self.from.clone(),
                source,
            }),
        }
    }

    /// Asks `person` for the key's password with `prompt`, three times at most, and opens the key.
    ///
    /// # Errors
    ///
    /// As for [`KeyText::open`], and [`KeyError::Prompt`] when no right password came.
    pub fn ask_open(&self, person: &mut dyn Person, prompt: &str) -> Result<SecretKey, KeyError> {
        password(person, prompt, |typed| {
            let step = Step::start("Opening the key, slow on purpose");
            let key = self.open(typed)?;
            match key {
                Some(_) => step.done("Opened the key"),
                None => step.failed("Wrong password for the key"),
            }
            Ok(key)
        })
    }
}

/// Without the key.
impl fmt::Debug for KeyText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyText")
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

/// Up to one byte more than a key may have. The buffer never grows: that would leave copies in freed memory.
pub(crate) fn read_bounded(mut reader: impl Read) -> io::Result<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(vec![0; KEY_LEN_MAX_BYTES + 1]);
    let mut len = 0;
    while len < bytes.len() {
        match reader.read(&mut bytes[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    bytes.truncate(len);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_key_file_is_refused() {
        let too_large = vec![b'a'; KEY_LEN_MAX_BYTES + 1];
        for bytes in [b"".as_slice(), b"\xff\xfe", &too_large] {
            let e = KeyText::from_reader(bytes, "stdin").expect_err("no key file");
            assert_eq!(e.to_string(), "stdin is no minisign key file");
        }
        let largest = &too_large[1..];
        KeyText::from_reader(largest, "stdin").expect("the limit passes");
    }

    #[test]
    fn debug_leaves_the_key_out() {
        let text = KeyText::from_reader(b"secret".as_slice(), "stdin").expect("text");
        assert_eq!(format!("{text:?}"), "KeyText { from: \"stdin\", .. }");
    }
}
