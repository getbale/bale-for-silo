//! What a start tells the server of the console and of the viewer's picks.

use bale_core::catalog::title::{StartRefusal, Title};
use bale_core::client_identity::ClientIdentity;
use bale_core::dotnet::format_fixed;
use bale_core::evidence::DeviceClaims;
use bale_core::formatting::DisplayMatch;
use bale_core::models::DeviceCapabilities;
use bale_core::player_session::contract::{Client, Device};
use bale_core::player_session::start_body::StartArguments;
use bale_core::title_choice::Launch;

use crate::player_flow::errors::Trouble;

/// What the console claims for one start, in the server's words and in those that choose a file.
pub struct Claims {
    device: Device,
    capabilities: DeviceCapabilities,
}

impl Claims {
    pub fn of(claims: &DeviceClaims) -> Result<Self, Trouble> {
        let unreadable = |_| Trouble::broken("The console's claims can't be read.");
        let json = serde_json::to_value(claims).map_err(unreadable)?;
        Ok(Self {
            capabilities: serde_json::from_value(json.clone()).map_err(unreadable)?,
            device: serde_json::from_value(json).map_err(unreadable)?,
        })
    }

    pub fn device(&self) -> &Device {
        &self.device
    }
}

/// A play of a title, as the viewer asked for it.
#[derive(Clone, Copy)]
pub struct Wish<'a> {
    pub title: &'a Title,
    pub launch: &'a Launch,
    pub display_match: Option<&'a DisplayMatch>,
    /// In seconds of the film. None: the server knows where the viewer stopped.
    pub place: Option<f64>,
}

impl Wish<'_> {
    /// `attempt`: a new id. `profile`: whose play it is.
    pub fn start(
        &self,
        claims: &Claims,
        profile: String,
        attempt: String,
        identity: ClientIdentity,
    ) -> Result<StartArguments, Trouble> {
        let launch = self.launch;
        let picked = (launch.file_id.as_deref(), launch.edition_id.as_deref());
        let title = self.title;
        let file = title.start_file(picked, self.display_match, &claims.capabilities);
        let file = file.map_err(refused)?;
        let id = launch.file_id.as_deref().or(file.file_id);
        Ok(StartArguments {
            file_id: id.unwrap_or_default().to_owned(),
            manages_dynamic_range: file.manages_dynamic_range,
            profile_id: profile,
            attempt_id: attempt,
            start_position: self.place,
            audio_index: launch.audio_index,
            subtitle_index: launch.subtitle_index,
            device: claims.device.clone(),
            client: Client {
                platform: identity.platform,
                client_version: identity.client_version,
                client_build: identity.client_build,
                client_channel: identity.client_channel,
                device_model: identity.device_model,
            },
        })
    }
}

fn refused(refusal: StartRefusal) -> Trouble {
    match refusal {
        StartRefusal::PickedFileGone => {
            Trouble::gone("The selected version is no longer available.")
        }
        StartRefusal::NothingPlayable => Trouble::impossible("This item has no playable version."),
    }
}

/// How long the server took, for the log. `is_early`: its offer was asked for before the player opened.
pub fn times(is_early: bool, offer_ms: f64, start_ms: f64) -> String {
    let early = if is_early { "yes" } else { "no" };
    let (offer, start) = (format_fixed(offer_ms, 0), format_fixed(start_ms, 0));
    format!("capabilities={offer}ms (early={early}) start={start}ms")
}

#[cfg(test)]
mod tests;
