#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("network error: {0}")]
    Network(String),
    #[error("{service} answered {status}: {message}")]
    Service { service: &'static str, status: u16, message: String },
    #[error("unexpected answer from {service}: {message}")]
    Protocol { service: &'static str, message: String },
    #[error("the sign-in code expired before it was used")]
    CodeExpired,
    #[error("sign-in was declined")]
    Declined,
    #[error("signed out: sign in again")]
    SignedOut,
    #[error("{0}")]
    Xsts(XstsProblem),
    #[error("the console couldn't start the session: {0}")]
    Console(String),
    #[error("the console refused: {0}")]
    Refused(String),
    #[error("timed out while {0}")]
    Timeout(&'static str),
    #[error("webrtc: {0}")]
    Rtc(String),
    #[error("stopped")]
    Stopped,
}

/// Why Xbox Live turned down an account that did sign in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum XstsProblem {
    #[error("this Microsoft account has no Xbox profile yet: create one at xbox.com")]
    NoXboxProfile,
    #[error("Xbox Live isn't available in this account's country or region")]
    RegionUnavailable,
    #[error("this account needs an adult to verify it at xbox.com")]
    AdultVerification,
    #[error("this is a child account: an adult must add it to a family group")]
    ChildAccount,
    #[error("Xbox Live refused the account (code {0})")]
    Other(u64),
}

impl XstsProblem {
    pub(crate) fn from_code(code: u64) -> Self {
        match code {
            2148916233 => Self::NoXboxProfile,
            2148916235 => Self::RegionUnavailable,
            2148916236 | 2148916237 => Self::AdultVerification,
            2148916238 => Self::ChildAccount,
            other => Self::Other(other),
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Self::Network(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Network(e.to_string())
    }
}

impl From<str0m::RtcError> for Error {
    fn from(e: str0m::RtcError) -> Self {
        Self::Rtc(e.to_string())
    }
}
