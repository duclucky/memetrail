use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write;
pub const NETWORK: &str = "solana";
pub const MAINNET_GENESIS: &str = "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d";
pub const USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
pub const WSOL: &str = "So11111111111111111111111111111111111111112";
pub fn sha256(value: impl AsRef<[u8]>) -> String {
    sha256_hex(Sha256::digest(value).as_slice())
}

pub(crate) fn sha256_hex(digest: &[u8]) -> String {
    let mut output = String::with_capacity(64);
    for byte in digest {
        write!(&mut output, "{byte:02x}").expect("formatting a String cannot fail");
    }
    output
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Fixture,
    Live,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixture => "fixture",
            Self::Live => "live",
        }
    }
    pub fn accepts(self, value: &str) -> bool {
        match self {
            Self::Live => is_solana_address(value),
            Self::Fixture => value.strip_prefix("fixture:").is_some_and(|id| {
                !id.is_empty()
                    && id.len() <= 88
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            }),
        }
    }
}

pub fn is_solana_address(value: &str) -> bool {
    if !(32..=44).contains(&value.len()) {
        return false;
    }
    bs58::decode(value)
        .onto(&mut [0; 32])
        .is_ok_and(|size| size == 32)
}
