use std::fmt;
use std::io::{self, ErrorKind};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the PlayStation values couldn't be read: {0}")]
    Values(String),
    #[error("an account ID is a number, or 12 characters ending in =")]
    AccountId,
    #[error("that isn't the whole address of the page after signing in")]
    SignInAddress,
    #[error("signing in to PlayStation failed: {0}")]
    SignIn(String),
    #[error("sign in to PlayStation again")]
    SignedOut,
    #[error("PlayStation doesn't know that")]
    NotFound,
    #[error("PlayStation's service didn't answer as expected: {0}")]
    Online(String),
    #[error("Rove has asked PlayStation enough for now: try again in {minutes} {}", if *minutes == 1 { "minute" } else { "minutes" })]
    TooOften { minutes: u64 },
    #[error("the code has 8 digits")]
    Code,
    #[error("the PlayStation isn't showing a code: open Settings > System > Remote Play > Link Device")]
    NotLinking,
    #[error("the PlayStation no longer knows this device: pair again")]
    NotPaired,
    #[error("the PlayStation didn't wake up: check Settings > System > Power Saving > Features Available in Rest Mode")]
    Asleep,
    #[error("Remote Play is turned off on the PlayStation: open Settings > System > Remote Play")]
    TurnedOff,
    #[error("{}", if *wrong { "that PIN is wrong" } else { "the account on the PlayStation has a PIN" })]
    PinWanted { wrong: bool },
    #[error("the PlayStation can't stream this way: {0}")]
    NotAccepted(String),
    #[error("the player: {0}")]
    Player(String),
    #[error("stopped")]
    Stopped,
    #[error("the PlayStation stopped answering")]
    Silent,
    #[error("{0}")]
    Refused(Refusal),
    #[error("the PlayStation gave an answer Rove doesn't understand: {0}")]
    Answer(&'static str),
    #[error("network: {0}")]
    Network(#[source] io::Error),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if timed_out(&e) {
            Error::Silent
        } else {
            Error::Network(e)
        }
    }
}

const WINDOWS_IO_PENDING: i32 = 997;

pub(crate) fn timed_out(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
        || cfg!(windows) && e.raw_os_error() == Some(WINDOWS_IO_PENDING)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    WrongCode,
    WrongAccount,
    Busy,
    Crashed,
    Version,
    Other { status: u16, reason: Option<u32> },
}

impl Refusal {
    pub(crate) fn new(status: u16, reason: Option<u32>) -> Self {
        match reason {
            Some(0x8010_8b09) => Refusal::WrongCode,
            Some(0x8010_8b02) => Refusal::WrongAccount,
            Some(0x8010_8b10) => Refusal::Busy,
            Some(0x8010_8b15) => Refusal::Crashed,
            Some(0x8010_8b11) => Refusal::Version,
            _ => Refusal::Other { status, reason },
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refusal::WrongCode => "the code is wrong or no longer valid",
            Refusal::WrongAccount => "this account isn't signed in on the PlayStation",
            Refusal::Busy => "another device is using Remote Play",
            Refusal::Crashed => "Remote Play stopped working on the PlayStation: restart it",
            Refusal::Version => "the PlayStation wants another version of Remote Play",
            Refusal::Other { status, reason: None } => {
                return write!(f, "the PlayStation refused (status {status})")
            }
            Refusal::Other { status, reason: Some(reason) } => {
                return write!(f, "the PlayStation refused (status {status}, reason {reason:08x})")
            }
        })
    }
}
