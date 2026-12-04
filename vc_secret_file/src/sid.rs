//! A Windows security identifier as its bytes, checked and printed as `S-1-5-21-...` on every OS.

use std::fmt;

/// The revision of every SID Windows makes.
const REVISION: u8 = 1;

/// The most sub-authorities a SID holds.
const SUB_AUTHORITIES_MAX: usize = 15;

/// The bytes before the sub-authorities: the revision, their count and the 6-byte identifier authority.
const HEADER_LEN: usize = 8;

/// A Windows security identifier: a user, a group or a well-known account.
///
/// It holds the SID's binary form, as Windows stores it in a token or a security descriptor, and prints it in the
/// string form `S-1-5-21-...` that `whoami /user` shows. Two SIDs are equal when their bytes are.
///
/// ```
/// use vc_secret_file::Sid;
///
/// // S-1-5-32-544, the local Administrators group
/// let bytes = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0];
/// let sid = Sid::from_bytes(&bytes).unwrap();
/// assert_eq!(sid.to_string(), "S-1-5-32-544");
/// assert_eq!(sid.as_bytes(), bytes);
/// ```
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Sid(Vec<u8>);

impl Sid {
    /// The SID whose binary form is `bytes`, checked: revision 1, at most 15 sub-authorities, and exactly as long as
    /// they say.
    ///
    /// # Errors
    ///
    /// [`SidError`] when `bytes` is not a SID.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SidError> {
        let (&revision, rest) = bytes.split_first().ok_or(SidError::Length { len: 0 })?;
        if revision != REVISION {
            return Err(SidError::Revision { revision });
        }
        let count = usize::from(*rest.first().ok_or(SidError::Length { len: bytes.len() })?);
        if count > SUB_AUTHORITIES_MAX {
            return Err(SidError::SubAuthorities { count });
        }
        if bytes.len() != HEADER_LEN + 4 * count {
            return Err(SidError::Length { len: bytes.len() });
        }
        Ok(Self(bytes.to_vec()))
    }

    /// The SID's binary form.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The identifier authority: 5 for NT accounts, as in `S-1-5-...`.
    fn authority(&self) -> u64 {
        self.0[2..HEADER_LEN]
            .iter()
            .fold(0, |acc, &b| (acc << 8) | u64::from(b))
    }

    /// The sub-authorities in order, the last one the account's relative id.
    fn sub_authorities(&self) -> impl Iterator<Item = u32> + '_ {
        self.0[HEADER_LEN..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
    }
}

impl fmt::Display for Sid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S-{}-{}", self.0[0], self.authority())?;
        for sub in self.sub_authorities() {
            write!(f, "-{sub}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Sid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Sid({self})")
    }
}

/// Why some bytes are not a SID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidError {
    /// The length does not match the count of sub-authorities.
    Length {
        /// The length in bytes.
        len: usize,
    },
    /// The revision is not 1.
    Revision {
        /// The first byte.
        revision: u8,
    },
    /// More than 15 sub-authorities.
    SubAuthorities {
        /// Their count.
        count: usize,
    },
}

impl fmt::Display for SidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length { len } => write!(
                f,
                "{len} bytes do not hold a SID of the length its header says"
            ),
            Self::Revision { revision } => write!(
                f,
                "a SID of revision {revision}; Windows makes revision 1 only"
            ),
            Self::SubAuthorities { count } => {
                write!(
                    f,
                    "a SID with {count} sub-authorities; it has at most {SUB_AUTHORITIES_MAX}"
                )
            }
        }
    }
}

impl std::error::Error for SidError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// S-1-5-21-1004336348-1177238915-682003330-1001, a user of a local machine.
    const USER: [u8; 28] = [
        1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 0xDC, 0xF4, 0xDC, 0x3B, 0x83, 0x3D, 0x2B, 0x46, 0x82,
        0x8B, 0xA6, 0x28, 0xE9, 0x03, 0, 0,
    ];

    #[test]
    fn a_user_sid_prints_as_whoami_shows_it() {
        let sid = Sid::from_bytes(&USER).unwrap();
        assert_eq!(
            sid.to_string(),
            "S-1-5-21-1004336348-1177238915-682003330-1001"
        );
        assert_eq!(
            format!("{sid:?}"),
            "Sid(S-1-5-21-1004336348-1177238915-682003330-1001)"
        );
    }

    #[test]
    fn a_well_known_sid_without_sub_authorities_prints() {
        // S-1-1-0, Everyone, has one sub-authority 0; S-1-5 with none is still a SID
        assert_eq!(
            Sid::from_bytes(&[1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0])
                .unwrap()
                .to_string(),
            "S-1-1-0"
        );
        assert_eq!(
            Sid::from_bytes(&[1, 0, 0, 0, 0, 0, 0, 5])
                .unwrap()
                .to_string(),
            "S-1-5"
        );
    }

    #[test]
    fn bytes_that_are_not_a_sid_are_refused() {
        assert_eq!(Sid::from_bytes(&[]), Err(SidError::Length { len: 0 }));
        assert_eq!(Sid::from_bytes(&[1]), Err(SidError::Length { len: 1 }));
        assert_eq!(
            Sid::from_bytes(&USER[..27]),
            Err(SidError::Length { len: 27 })
        );
        assert_eq!(
            Sid::from_bytes(&[2, 0, 0, 0, 0, 0, 0, 5]),
            Err(SidError::Revision { revision: 2 })
        );
        let mut many = vec![1, 16, 0, 0, 0, 0, 0, 5];
        many.extend([0; 64]);
        assert_eq!(
            Sid::from_bytes(&many),
            Err(SidError::SubAuthorities { count: 16 })
        );
    }

    #[test]
    fn sids_are_equal_by_their_bytes() {
        let a = Sid::from_bytes(&USER).unwrap();
        let mut other = USER;
        other[24] ^= 1;
        assert_eq!(a, Sid::from_bytes(&USER).unwrap());
        assert_ne!(a, Sid::from_bytes(&other).unwrap());
    }
}
