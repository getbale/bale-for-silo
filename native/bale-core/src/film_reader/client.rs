//! The one client of the player's film reader. Films share its connections, and what it learnt about the servers.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use huitzil_transport_http::{CertificateCheck, HttpClient, HttpClientConfig};
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

use crate::range_stream::StreamError;

static CLIENT: Mutex<Option<HttpClient>> = Mutex::new(None);

fn current() -> MutexGuard<'static, Option<HttpClient>> {
    CLIENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The client, made when it is first asked for.
pub fn shared() -> Result<HttpClient, StreamError> {
    let mut current = current();
    if let Some(client) = current.as_ref() {
        return Ok(client.clone());
    }
    let client = HttpClient::new(&HttpClientConfig {
        certificate_check: SystemCheck::new().map(|check| Arc::new(check) as _),
        ..HttpClientConfig::default()
    })
    .map_err(|_| StreamError::Network)?;
    Ok(current.insert(client).clone())
}

/// The client if a film or [`super::known_servers`] has needed it.
pub fn existing() -> Option<HttpClient> {
    current().clone()
}

/// The next film gets a new client, which knows no server. One that is still open keeps the old one.
pub fn forget() {
    *current() = None;
}

/// The device is on another network: idle connections are dead there, and HTTP/3 may or may not work.
pub fn network_changed() {
    if let Some(client) = existing() {
        client.network_changed();
    }
}

/// Asks the system about a certificate that the bundled roots refuse. It can know the issuer, or fetch a certificate that
/// the server left out, as `http.rs` has it for every other request.
struct SystemCheck(rustls_platform_verifier::Verifier);

impl SystemCheck {
    fn new() -> Option<Self> {
        let provider = Arc::new(crate::http::tls_provider());
        rustls_platform_verifier::Verifier::new(provider)
            .ok()
            .map(Self)
    }
}

impl CertificateCheck for SystemCheck {
    fn accept(&self, host: &str, chain: &[&[u8]]) -> bool {
        let certificates: Vec<_> = chain.iter().map(|der| CertificateDer::from(*der)).collect();
        let (Ok(name), Some((own, others))) =
            (ServerName::try_from(host), certificates.split_first())
        else {
            return false;
        };
        self.0
            .verify_server_cert(own, others, &name, &[], UnixTime::now())
            .is_ok()
    }
}
