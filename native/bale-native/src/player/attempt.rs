//! What one attempt at the film keeps to from its beginning, whatever the viewer or the debug server sets meanwhile.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use bale_app::in_session::kept::Keeper;
#[cfg(feature = "debug-probes")]
use bale_app::player_host::Ask;
#[cfg(feature = "debug-probes")]
use bale_app::player_host::debug::Settings;
use bale_core::app_storage::{self, device};
use bale_core::buffering::Mode;
use bale_core::models::DecodeClaim;
use bale_core::player_session::contract::Device;
use bale_core::player_session::delivery_choice::DeliveryChoice;
use bale_core::player_session::features::Limits;
use bale_core::player_session::start_body::StartArguments;
use bale_core::smoothness::SmoothnessMeter;
use bale_core::viewer_settings::AskMode;

use super::visit::Visit;
#[cfg(feature = "debug-probes")]
use crate::abi::debug_server;

pub struct Attempt {
    /// Settings › Playback › SDR Brightness.
    pub sdr_white_nits: i32,
    /// The viewer's Hardware Decoding is 4K Only.
    pub hardware_only_above_1080p: bool,
    /// The hardware's decoders as this attempt claimed them.
    pub hardware_decode: Vec<DecodeClaim>,
    /// What its start will send, but for the place.
    pub start: Option<StartArguments>,
    /// How smoothly it plays, over all its films.
    pub meter: Arc<Mutex<SmoothnessMeter>>,
    #[cfg(feature = "debug-probes")]
    pub settings: Settings,
    /// The log has its settings of FFmpeg.
    #[cfg(feature = "debug-probes")]
    pub is_tuning_told: bool,
    /// The library that hands over a film's packets has failed it, or can't be had.
    #[cfg(feature = "debug-probes")]
    pub refuses_packets: bool,
    /// A film of it went through that library: the next ones are seeks, skips or reconnects.
    #[cfg(feature = "debug-probes")]
    pub had_packets: bool,
}

impl Attempt {
    fn new(#[cfg(feature = "debug-probes")] settings: Settings) -> Self {
        let stores = app_storage::here();
        Self {
            sdr_white_nits: device::sdr_white_nits(stores),
            hardware_only_above_1080p: device::hardware_decoding(stores)
                == device::HARDWARE_ABOVE_1080P,
            hardware_decode: Vec::new(),
            start: None,
            meter: Arc::new(Mutex::new(SmoothnessMeter::new())),
            #[cfg(feature = "debug-probes")]
            settings,
            #[cfg(feature = "debug-probes")]
            is_tuning_told: false,
            #[cfg(feature = "debug-probes")]
            refuses_packets: false,
            #[cfg(feature = "debug-probes")]
            had_packets: false,
        }
    }

    /// The decoders of the hardware among those that a start claims.
    pub fn claims(&mut self, device: &Device) {
        let of_hardware = device
            .video_decode
            .iter()
            .filter(|decoder| decoder.hardware);
        self.hardware_decode = of_hardware.map(DecodeClaim::from).collect();
    }
}

#[cfg(feature = "debug-probes")]
impl Attempt {
    pub fn asks_rav1g(&self) -> bool {
        self.settings.claims.asks_rav1g()
    }

    pub fn delivery(&self) -> DeliveryChoice {
        let choice = self
            .settings
            .delivery
            .clone()
            .map(serde_json::Value::String);
        choice
            .and_then(|choice| serde_json::from_value(choice).ok())
            .unwrap_or_default()
    }

    pub fn ignores_limits(&self) -> bool {
        self.settings.ignores_limits
    }
}

#[cfg(not(feature = "debug-probes"))]
impl Attempt {
    pub fn asks_rav1g(&self) -> bool {
        true
    }

    pub fn delivery(&self) -> DeliveryChoice {
        DeliveryChoice::Auto
    }

    pub fn ignores_limits(&self) -> bool {
        false
    }
}

/// The visit's attempt of now, which stays until the next one begins.
#[derive(Default)]
pub struct Attempts {
    now: RefCell<Option<Attempt>>,
    /// What the debug server's switches say, as the page told it last.
    #[cfg(feature = "debug-probes")]
    settings: RefCell<Settings>,
}

impl Attempts {
    /// None before the first one.
    pub fn with<T>(&self, work: impl FnOnce(&mut Attempt) -> T) -> Option<T> {
        self.now.borrow_mut().as_mut().map(work)
    }

    #[cfg(feature = "debug-probes")]
    pub fn hear_settings(&self, settings: Settings) {
        *self.settings.borrow_mut() = settings;
    }

    /// Nothing of the server's word about the connection holds this attempt back.
    pub fn ignores_limits(&self) -> bool {
        self.with(|attempt| attempt.ignores_limits())
            .unwrap_or(false)
    }
}

impl Visit {
    pub fn begin_attempt(&self) {
        #[cfg(feature = "debug-probes")]
        let attempt = Attempt::new(self.debug_settings());
        #[cfg(not(feature = "debug-probes"))]
        let attempt = Attempt::new();
        *self.attempts.now.borrow_mut() = Some(attempt);
    }

    /// The debug server's switches as they are now.
    #[cfg(feature = "debug-probes")]
    pub fn debug_settings(&self) -> Settings {
        // The page answers from inside the call (`bale_player_debug_settings`).
        self.host.ask(&Ask::DebugSettings);
        let mut settings = self.attempts.settings.borrow().clone();
        settings.ignores_limits = debug_server::network_limits().are_ignored();
        settings
    }

    /// Whether the quality may be lowered, as the viewer has set it. A film may start before the server has said so.
    pub fn lowering(&self) -> Mode {
        let known = self.session.memory.settings.known();
        let keeper = Keeper::of(&self.session);
        match keeper.buffering_mode(app_storage::here(), &known.playback) {
            AskMode::Never => Mode::Never,
            AskMode::Ask => Mode::Ask,
            AskMode::Always => Mode::Always,
        }
    }

    pub fn limits(&self) -> Limits {
        Limits {
            mode: self.lowering(),
            ignored: self.attempts.ignores_limits(),
        }
    }
}
