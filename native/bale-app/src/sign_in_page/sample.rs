//! Sign-in with made-up servers, for the debug server: what is chosen changes only what is made up, and nothing is sent.

use bale_core::account_calls::device::Code;
use bale_core::lan_search::FoundServer;

use super::SignInPage;
use super::address::Chosen;
use super::password::PasswordForm;
use crate::host::NewServer;

pub(super) const SAMPLE_NAME: &str = "Example server";
/// An address without encryption, from the range that is for examples.
const PLAIN_ADDRESS: &str = "http://192.0.2.10:8090";

/// What it shows first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Address,
    /// With the question about HTTP.
    Consent,
    /// With servers found on the network.
    Nearby,
    Code,
    /// The server ended the login.
    Expired,
    Password,
}

impl Sample {
    /// With an address to type.
    pub fn of_address() -> Option<Self> {
        Some(Self::Address)
    }

    /// With a code to scan.
    pub fn of_code() -> Option<Self> {
        Some(Self::Code)
    }
}

impl SignInPage {
    pub(super) fn open_sample(&mut self, sample: Sample) {
        self.is_expired = sample == Sample::Expired;
        self.password = PasswordForm::default();
        match sample {
            Sample::Address => self.open_address("", None),
            Sample::Consent => {
                self.open_address(PLAIN_ADDRESS, None);
                self.ask_about(PLAIN_ADDRESS);
            }
            Sample::Nearby => {
                self.open_address("", None);
                let server = |id: &str, name: &str, address: &str| FoundServer {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    address: address.to_owned(),
                };
                self.take_found(vec![
                    server("preview-first", "Living room", PLAIN_ADDRESS),
                    server("preview-second", "Media room", "http://192.0.2.11:8090"),
                ]);
            }
            Sample::Code | Sample::Expired | Sample::Password => {
                let address = self.open_server();
                let address = address.unwrap_or_else(|| "https://example.com".to_owned());
                self.sign_in_to(address, false);
                if sample == Sample::Password {
                    self.open_password();
                }
            }
        }
    }

    /// The sample's question, as after Connect.
    fn ask_about(&mut self, address: &str) {
        self.ask_for_consent(Chosen {
            address: address.to_owned(),
            new: Some(NewServer::default()),
            opener: None,
        });
    }

    /// The sample's code, which nothing waits for.
    pub(super) fn show_sample_code(&mut self) {
        if let Some(login) = &mut self.login {
            SAMPLE_NAME.clone_into(&mut login.name);
        }
        self.show_code(&Code {
            device_code: Some("preview".to_owned()),
            user_code: Some("K7Q2XMRT".to_owned()),
            verification_uri: Some("https://example.com/activate".to_owned()),
            verification_uri_complete: Some(
                "https://example.com/activate?code=K7Q2XMRT".to_owned(),
            ),
            ..Code::default()
        });
    }
}
