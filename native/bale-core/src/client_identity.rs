//! Who this install is, reported to the Silo server with every request, so that it shows correctly under the account's
//! devices and in the server's activity.

use serde::{Deserialize, Serialize};

use crate::device_naming::device_name;
use crate::dotnet::is_blank;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct ClientIdentity {
    /// The same for as long as the app stays installed ([`crate::app_storage::device`]).
    pub device_id: String,
    /// The name the owner gave this device, shown to the approver and under the account's devices.
    pub device_name: String,
    pub platform: String,
    pub client_name: String,
    pub client_version: Option<String>,
    pub client_build: Option<String>,
    /// How the build got here.
    pub client_channel: Option<String>,
    /// "tv" or "desktop" here; the server keys per-client settings on it.
    pub client_family: Option<String>,
    /// The hardware's name, sent only as the playback device's model.
    pub device_model: Option<String>,
}

/// What Windows says of the device and of the app's package.
#[derive(Clone, Debug, Default)]
pub struct DeviceFacts {
    pub is_xbox: bool,
    /// The console's own name.
    pub friendly_name: String,
    /// "Xbox Series X".
    pub product_name: String,
    /// Major, minor and build of the package.
    pub version: [u16; 3],
}

impl ClientIdentity {
    /// `is_sideload`: a test build, which nobody got from the Store.
    pub fn of(facts: &DeviceFacts, device_id: String, is_sideload: bool) -> Self {
        let product = match is_blank(Some(&facts.product_name)) {
            true => "Xbox",
            false => &facts.product_name,
        };
        let model = facts.is_xbox.then(|| product.to_owned());
        let either = |on_xbox: &str, elsewhere: &str| {
            if facts.is_xbox { on_xbox } else { elsewhere }.to_owned()
        };
        let [major, minor, build] = facts.version;
        Self {
            device_id,
            device_name: device_name(&facts.friendly_name, model.as_deref()),
            platform: either("xbox", "windows"),
            client_name: "Bale".to_owned(),
            client_version: Some(format!("{major}.{minor}.{build}")),
            client_build: Some(build.to_string()),
            client_channel: Some(if is_sideload { "sideload" } else { "release" }.to_owned()),
            client_family: Some(either("tv", "desktop")),
            device_model: model,
        }
    }

    /// The app, its version, the console and how the build got there ("Bale/0.2.9032 (Xbox One S; sideload)"), for the user's
    /// own server, which shows it in its activity log and playback sessions. A request that leaves the server names only the
    /// product, and so do pictures and the probes of a server nobody chose yet. The console's own name isn't in it: people
    /// put their names there.
    pub fn user_agent(&self) -> String {
        let mut agent = token(&self.client_name);
        if agent.is_empty() {
            agent.push_str("Bale");
        }
        let version = token(self.client_version.as_deref().unwrap_or_default());
        if !version.is_empty() {
            agent = format!("{agent}/{version}");
        }
        let device = self.device_model.as_deref().unwrap_or(&self.platform);
        let about: Vec<_> = [device, self.client_channel.as_deref().unwrap_or_default()]
            .map(comment)
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        match about.is_empty() {
            true => agent,
            false => format!("{agent} ({})", about.join("; ")),
        }
    }

    /// What a request says its sender with, in the order Silo's official clients send it. The login is added per request
    /// (`sign_in/headers.rs`).
    pub fn headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("User-Agent", self.user_agent()),
            ("X-Silo-Device-Id", self.device_id.clone()),
            // A start resolves this device's own settings (the audio language) by this name, not by the one above
            // (docs/playback-api.md).
            ("X-Device-ID", self.device_id.clone()),
            ("X-Silo-Device-Name", self.device_name.clone()),
            ("X-Silo-Device-Platform", self.platform.clone()),
            ("X-Silo-Client", self.client_name.clone()),
        ];
        let optional = [
            ("X-Silo-Client-Version", &self.client_version),
            ("X-Silo-Client-Build", &self.client_build),
            ("X-Silo-Client-Channel", &self.client_channel),
            ("X-Silo-Client-Family", &self.client_family),
        ];
        headers.extend(optional.into_iter().filter_map(|(name, value)| {
            let value = value.as_deref().filter(|value| !is_blank(Some(value)))?;
            Some((name, value.to_owned()))
        }));
        headers
    }
}

/// The characters of a product's name or version that HTTP allows there.
fn token(value: &str) -> String {
    let is_allowed = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
    value.chars().filter(is_allowed).collect()
}

/// Plain text for the part in brackets, without the characters that would end it.
fn comment(value: &str) -> String {
    let is_plain = |c: &char| matches!(c, ' '..='~') && !matches!(c, '(' | ')' | '\\' | ';');
    let plain: String = value.chars().filter(is_plain).collect();
    plain.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the C# code (`DeviceIdentity.cs`, `SiloRequestHeaders.cs`) made of a name, a product and a kind of device.
    type Recorded = (
        Option<String>,
        Option<String>,
        bool,
        ClientIdentity,
        Vec<(String, String)>,
    );

    #[test]
    fn every_device_says_who_it_is_as_it_always_did() {
        let text = include_str!("../tests/fixtures/client-identities.json");
        let recorded: Vec<Recorded> = serde_json::from_str(text).unwrap();
        assert_eq!(recorded.len(), 70);
        for (friendly_name, product_name, is_xbox, expected, headers) in recorded {
            let facts = DeviceFacts {
                is_xbox,
                friendly_name: friendly_name.unwrap_or_default(),
                product_name: product_name.unwrap_or_default(),
                version: [0, 2, 9058],
            };
            let identity = ClientIdentity::of(&facts, expected.device_id.clone(), true);
            assert_eq!(identity, expected, "{facts:?}");
            let sent: Vec<_> = (identity.headers().into_iter())
                .map(|(name, value)| (name.to_owned(), value))
                .collect();
            assert_eq!(sent, headers, "{facts:?}");
        }
    }

    #[test]
    fn a_store_build_says_so_and_what_is_blank_is_not_sent() {
        let facts = DeviceFacts::default();
        let mut identity = ClientIdentity::of(&facts, "id".to_owned(), false);
        assert_eq!(identity.user_agent(), "Bale/0.0.0 (windows; release)");
        identity.client_name = "()".to_owned();
        identity.client_version = None;
        identity.client_build = Some(" ".to_owned());
        identity.client_channel = Some("\u{e9}\\;".to_owned());
        identity.client_family = None;
        identity.platform = String::new();
        assert_eq!(identity.user_agent(), "Bale");
        let names: Vec<_> = identity.headers().iter().map(|header| header.0).collect();
        assert_eq!(names[5..], ["X-Silo-Client", "X-Silo-Client-Channel"]);
    }
}
