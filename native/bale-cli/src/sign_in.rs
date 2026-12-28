//! Signing in with a code that somebody approves on a phone or computer.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use bale_core::account_calls::device::{self, Code, CodeArguments, Poll, StartArguments};
use bale_core::api::{ApiError, Stop};
use bale_core::api_session::ApiSession;
use bale_core::server_address::{Scheme, candidates};
use bale_core::sign_in::SignIn;

use crate::failure::{Done, Failure};
use crate::session::{device_headers, identity, now};

/// A server that nobody has signed in to yet.
fn server(typed: &str) -> Done<ApiSession> {
    let addresses = candidates(typed, Scheme::Auto, "");
    let addresses = addresses.map_err(|why| Failure::Misused(why.text()))?;
    // With encryption, unless the address says otherwise.
    let address = addresses.into_iter().next().ok_or(Failure::Usage)?;
    Ok(ApiSession::of_device(address, device_headers()))
}

pub fn capability(typed: &str, stop: &Stop, out: &mut impl Write) -> Done {
    let capability = server(typed)?.with_login(stop, device::capability)?;
    let capability = serde_json::to_value(capability).unwrap_or_default();
    let said = |name: &str| capability.get(name).cloned().unwrap_or_default();
    writeln!(
        out,
        "device sign-in: {}, cancel: {}, opened signal: {}",
        said("state").as_str().unwrap_or("unknown"),
        said("cancel"),
        said("opened_signal")
    )?;
    Ok(())
}

/// A code, and what the server is asked with about it.
struct Offer {
    code: Code,
    arguments: CodeArguments,
    ends_at: i64,
}

fn begin(server: &ApiSession, stop: &Stop) -> Done<Offer> {
    let identity = identity();
    let arguments = StartArguments {
        name: identity.device_name,
        platform: identity.platform,
    };
    let code = server.with_login(stop, |api| device::start(api, &arguments))?;
    let code = code.unwrap_or_default();
    let device_code = code.device_code.clone();
    let device_code = device_code.ok_or_else(|| Failure::said("The server gave no code."))?;
    Ok(Offer {
        ends_at: code.ends_at(now()),
        arguments: CodeArguments { code: device_code },
        code,
    })
}

impl Offer {
    /// An abandoned code can't be approved later. Its own request: whoever waited may have given up.
    fn cancel(&self, server: &ApiSession) -> Result<(), ApiError> {
        server.with_login(&Stop::default(), |api| device::cancel(api, &self.arguments))
    }

    fn page(&self) -> &str {
        self.code
            .verification_uri
            .as_deref()
            .unwrap_or("the server")
    }

    fn user_code(&self) -> &str {
        self.code.user_code.as_deref().unwrap_or("(none)")
    }
}

pub fn pair_test(typed: &str, stop: &Stop, out: &mut impl Write) -> Done {
    let server = server(typed)?;
    let offer = begin(&server, stop)?;
    let left = offer.ends_at - now();
    let (code, page) = (offer.user_code(), offer.page());
    writeln!(
        out,
        "server issued code {code} for {page}, valid for {left} s"
    )?;
    offer.cancel(&server)?;
    Ok(writeln!(out, "canceled it again")?)
}

/// `path`: where the sign-in is kept.
pub fn login(typed: &str, path: PathBuf, stop: &Stop, out: &mut impl Write) -> Done {
    let server = server(typed)?;
    let offer = begin(&server, stop)?;
    writeln!(
        out,
        "Go to {} and enter {}",
        offer.page(),
        offer.user_code()
    )?;
    if let Some(link) = &offer.code.verification_uri_complete {
        writeln!(out, "(or open {link})")?;
    }
    match wait_for_approval(&server, &offer, stop, out) {
        Ok(approved) => keep(server.shown_address(), approved, path, out),
        Err(failure) => {
            if stop.is_stopped() {
                offer.cancel(&server)?;
            }
            Err(failure)
        }
    }
}

fn wait_for_approval(
    server: &ApiSession,
    offer: &Offer,
    stop: &Stop,
    out: &mut impl Write,
) -> Done<Poll> {
    let over = |why: &str| Failure::said(format!("Not signed in: {why}"));
    let mut interval = offer.code.interval();
    let mut is_opened = false;
    loop {
        if !stop.wait(Duration::from_secs(interval)) {
            return Err(ApiError::Stopped.into());
        }
        if now() >= offer.ends_at {
            return Err(over("expired"));
        }
        let poll = match server.with_login(stop, |api| device::poll(api, &offer.arguments)) {
            // The code's row is gone: it expired on the server.
            Err(ApiError::Refused(refusal)) if refusal.status == 404 => {
                return Err(over("expired"));
            }
            answer => answer?.unwrap_or_default(),
        };
        if poll.opened == Some(true) && !is_opened {
            is_opened = true;
            writeln!(out, "Link opened, waiting for approval...")?;
        }
        interval = poll.interval().unwrap_or(interval);
        match poll.status {
            Some("approved") if poll.tokens.is_some() => return Ok(poll),
            Some("denied") => return Err(over("denied")),
            Some("canceled") => return Err(over("canceled")),
            Some("expired" | "consumed") => return Err(over("expired")),
            _ => {}
        }
    }
}

fn keep(server: &str, approved: Poll, path: PathBuf, out: &mut impl Write) -> Done {
    let session = ApiSession::of_viewer(server.to_owned(), device_headers());
    let sign_in = session.sign_in().ok_or(Failure::Usage)?;
    let known = |text: Option<String>| text.filter(|text| !text.is_empty());
    sign_in.sign_in(bale_core::sign_in::Fresh {
        tokens: approved.tokens.unwrap_or_default(),
        profile: known(approved.profile_id),
        proof: known(approved.profile_token),
    });
    if !SignIn::keep_in_file(sign_in, path.clone(), server.to_owned())? {
        return Err(Failure::said("The server gave no sign-in."));
    }
    let known = sign_in.known();
    let name = known.account.and_then(|account| account.username);
    writeln!(
        out,
        "Signed in as {}, profile {}. Sign-in saved to {}.",
        name.as_deref().unwrap_or("(no name)"),
        known.profile.as_deref().unwrap_or("(server default)"),
        path.display()
    )?;
    Ok(())
}
