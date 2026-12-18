//! 32-byte BLAKE3 file hash.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::str::FromStr;

/// Length of a BLAKE3 digest in bytes.
pub const BLAKE3_HASH_LEN: usize = 32;

const HEX_LEN: usize = BLAKE3_HASH_LEN * 2;

/// A 32-byte BLAKE3 digest.
///
/// Kept as `[u8; 32]` in memory, stored in SQLite as `BLOB` of exactly 32
/// bytes, and serialized to JSON/TypeScript as a 64-character hex string.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Blake3Hash([u8; BLAKE3_HASH_LEN]);

impl Blake3Hash {
    /// Wraps raw digest bytes.
    pub fn from_bytes(bytes: [u8; BLAKE3_HASH_LEN]) -> Self {
        Self(bytes)
    }

    /// Borrows the raw digest bytes.
    pub fn as_bytes(&self) -> &[u8; BLAKE3_HASH_LEN] {
        &self.0
    }

    /// Lowercase hex representation (64 characters).
    pub fn to_hex(&self) -> String {
        use std::fmt::Write as _;
        let mut output = String::with_capacity(HEX_LEN);
        for byte in self.0 {
            let _ = write!(output, "{byte:02x}");
        }
        output
    }
}

impl fmt::Debug for Blake3Hash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Blake3Hash({})", self.to_hex())
    }
}

impl fmt::Display for Blake3Hash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

impl From<[u8; BLAKE3_HASH_LEN]> for Blake3Hash {
    fn from(bytes: [u8; BLAKE3_HASH_LEN]) -> Self {
        Self::from_bytes(bytes)
    }
}

impl AsRef<[u8]> for Blake3Hash {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl TryFrom<&[u8]> for Blake3Hash {
    type Error = HashParseError;

    fn try_from(value: &[u8]) -> Result<Self, Self::Error> {
        let bytes: [u8; BLAKE3_HASH_LEN] =
            value
                .try_into()
                .map_err(|_| HashParseError::InvalidLength {
                    expected: BLAKE3_HASH_LEN,
                    actual: value.len(),
                })?;
        Ok(Self(bytes))
    }
}

impl TryFrom<Vec<u8>> for Blake3Hash {
    type Error = HashParseError;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        Self::try_from(value.as_slice())
    }
}

impl FromStr for Blake3Hash {
    type Err = HashParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != HEX_LEN {
            return Err(HashParseError::InvalidLength {
                expected: HEX_LEN,
                actual: value.len(),
            });
        }

        let mut bytes = [0u8; BLAKE3_HASH_LEN];
        for (index, pair) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
            let high = hex_value(pair[0])?;
            let low = hex_value(pair[1])?;
            bytes[index] = (high << 4) | low;
        }
        Ok(Self(bytes))
    }
}

fn hex_value(byte: u8) -> Result<u8, HashParseError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        other => Err(HashParseError::InvalidHexCharacter(other as char)),
    }
}

impl Serialize for Blake3Hash {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Blake3Hash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        value.parse().map_err(de::Error::custom)
    }
}

/// Errors produced while parsing a BLAKE3 hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashParseError {
    /// The value did not have the expected length.
    InvalidLength { expected: usize, actual: usize },
    /// The value contained a non-hex character.
    InvalidHexCharacter(char),
}

impl fmt::Display for HashParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(
                    formatter,
                    "BLAKE3 hash must be {expected} bytes long, got {actual}"
                )
            }
            Self::InvalidHexCharacter(character) => {
                write!(
                    formatter,
                    "invalid hex character '{character}' in BLAKE3 hash"
                )
            }
        }
    }
}

impl std::error::Error for HashParseError {}
