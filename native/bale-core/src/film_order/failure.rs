//! Why a mount of a film didn't open. None of it holds an address or a text from outside.

use crate::range_stream::StreamError;
use crate::sign_in::NoLogin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Nobody wants the film any more. Not a failure to anyone who hears of it.
    Cancelled,
    /// The server refused to continue a remux in the middle (409): it wants to be asked for the film's place again.
    RangeRefused,
    /// Nothing follows the film's place. It ends there.
    EmptyTail,
    /// The film has to be opened once more, without the packets' library.
    PacketsRefused,
    /// Bale's own word that this film can't play so, for the log.
    Unplayable(&'static str),
    /// The planned audio track isn't there or can't be told from the others.
    Audio {
        decoder_unsupported: bool,
    },
    /// A part said no, with the number the server is told.
    Refused {
        hresult: i32,
        is_network: bool,
    },
    /// The engine did. Neither the decoder's nor the network's fault.
    Engine {
        hresult: i32,
    },
    Panicked,
}

const fn hresult(code: u32) -> i32 {
    code.cast_signed()
}

// What the server was always told of these failures: .NET's numbers for its exceptions.
const EXCEPTION: i32 = hresult(0x8013_1500);
const INVALID_DATA: i32 = hresult(0x8013_1501);
const INVALID_OPERATION: i32 = hresult(0x8013_1509);
const NOT_SUPPORTED: i32 = hresult(0x8013_1515);
const INPUT_OUTPUT: i32 = hresult(0x8013_1620);
const DISPOSED: i32 = hresult(0x8013_1622);
const END_OF_STREAM: i32 = hresult(0x8007_0026);
const UNEXPECTED: i32 = hresult(0x8000_FFFF);

impl Failure {
    pub const OUT_OF_THREADS: Self = Self::Refused {
        hresult: hresult(0x8007_000E),
        is_network: false,
    };
    pub(super) const OUT_OF_ORDER: Self = Self::Refused {
        hresult: INVALID_OPERATION,
        is_network: false,
    };

    pub fn refused(hresult: i32) -> Self {
        Self::Refused {
            hresult,
            is_network: false,
        }
    }

    /// Of a film that can be read anywhere.
    pub fn of_file(error: StreamError) -> Self {
        let network = |hresult| Self::Refused {
            hresult,
            is_network: true,
        };
        match error {
            StreamError::Disposed => Self::refused(DISPOSED),
            StreamError::Status | StreamError::Unauthorized | StreamError::Busy => {
                network(EXCEPTION)
            }
            StreamError::InvalidRange | StreamError::Network => network(INPUT_OUTPUT),
            StreamError::ShortBody => network(END_OF_STREAM),
            StreamError::NoLength => {
                Self::Unplayable("The media response has no valid total length.")
            }
            StreamError::RangeRefused | StreamError::HlsUnsupported => {
                Self::refused(INVALID_OPERATION)
            }
        }
    }

    /// Of the login that the film's requests carry. Another viewer has no use for this one's film.
    pub fn of_login(error: NoLogin) -> Self {
        match error {
            NoLogin::Stopped | NoLogin::OtherViewer => Self::Cancelled,
            NoLogin::Over | NoLogin::Failed(_) => Self::Refused {
                hresult: EXCEPTION,
                is_network: true,
            },
            NoLogin::Empty => Self::refused(INVALID_DATA),
        }
    }

    /// Of a remux or an HLS film, which only goes forwards.
    pub fn of_forward(error: StreamError) -> Self {
        match error {
            StreamError::RangeRefused => Self::RangeRefused,
            StreamError::HlsUnsupported => Self::refused(NOT_SUPPORTED),
            StreamError::InvalidRange => {
                Self::Unplayable("The progressive stream did not answer from its origin.")
            }
            StreamError::Status
            | StreamError::Network
            | StreamError::Unauthorized
            | StreamError::Busy => Self::of_file(error),
            StreamError::Disposed | StreamError::ShortBody | StreamError::NoLength => {
                Self::refused(INVALID_OPERATION)
            }
        }
    }

    /// The number that the log and the server get. 0: there is none.
    pub fn hresult(self) -> i32 {
        match self {
            Self::Cancelled | Self::EmptyTail | Self::PacketsRefused => 0,
            Self::RangeRefused | Self::Audio { .. } => EXCEPTION,
            Self::Unplayable(_) => INVALID_DATA,
            Self::Refused { hresult, .. } | Self::Engine { hresult } => hresult,
            Self::Panicked => UNEXPECTED,
        }
    }

    /// No answer came, or it broke off. What a server refuses is something else.
    pub fn is_lost_connection(self) -> bool {
        matches!(
            self,
            Self::Refused {
                hresult: INPUT_OUTPUT | END_OF_STREAM,
                is_network: true,
            }
        )
    }

    /// Of a reader that hands over packets: another one may do better. The server's refusal holds for every reader.
    pub fn is_of_the_packets(self) -> bool {
        self != Self::Cancelled && !self.is_network()
    }

    pub fn is_network(self) -> bool {
        matches!(
            self,
            Self::RangeRefused
                | Self::Refused {
                    is_network: true,
                    ..
                }
        )
    }
}
