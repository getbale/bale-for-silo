//! What sign-in asks for: a server that is saved and opened, and the login that is kept.

use super::Navigation;
use super::host::{Call, Host};
use super::target::Target;
use crate::host::{NewServer, Request, Told};
use crate::sign_in_page::Opens;

impl Navigation {
    pub(super) fn on_sign_in_request(&mut self, host: &mut dyn Host, id: u64, request: Request) {
        let Some(&Target::SignIn {
            opens,
            chooses,
            sample,
        }) = self.target(id)
        else {
            return;
        };
        let is_sample = sample.is_some();
        match request {
            Request::UseServer {
                address,
                new,
                allows_http,
            } => {
                let asks_again = opens == Opens::Expired && new.is_none();
                let is_saved = self.save_server(host, &address, new, allows_http, is_sample);
                if !is_saved {
                    self.tell(id, Told::ServerRefused);
                } else if is_sample || asks_again {
                    self.server_is_ready(host, id, address, is_sample);
                } else {
                    self.use_server(host, id, address, chooses);
                }
            }
            // A page with made-up servers signs nobody in.
            Request::SignedIn { ticket } if !is_sample => {
                let is_kept = host.call(Call::KeepLogin { ticket }).is_done;
                self.tell(id, Told::SignInKept { is_kept });
                if is_kept {
                    self.go_on(host, false);
                }
            }
            _ => {}
        }
    }

    fn save_server(
        &mut self,
        host: &mut dyn Host,
        address: &str,
        new: Option<NewServer>,
        allows_http: bool,
        is_sample: bool,
    ) -> bool {
        let approve = Call::ApproveHttp {
            address: address.to_owned(),
            is_sample,
        };
        if allows_http && !host.call(approve).is_done {
            return false;
        }
        let Some(server) = new else {
            return true;
        };
        let save = Call::SaveServer {
            address: address.to_owned(),
            server,
            is_sample,
        };
        let is_saved = host.call(save).is_done;
        if is_saved && !is_sample {
            // The old server's pages are never to be reached any more.
            self.journal.forget_what_is_behind();
        }
        is_saved
    }

    /// An account that is signed in to the server already goes on to its profiles.
    fn use_server(&mut self, host: &mut dyn Host, id: u64, address: String, chooses: bool) {
        let saved = host.call(Call::OpenSaved {
            address: address.clone(),
        });
        if saved.has_failed {
            self.tell(id, Told::ServerRefused);
        } else if saved.is_done {
            self.go_on(host, chooses);
        } else {
            self.server_is_ready(host, id, address, false);
        }
    }

    fn server_is_ready(
        &mut self,
        host: &mut dyn Host,
        page: u64,
        address: String,
        is_sample: bool,
    ) {
        let ready = Call::ServerReady {
            page,
            address,
            can_go_back: self.journal.can_go_back(),
            is_sample,
        };
        if !host.call(ready).is_done {
            self.tell(page, Told::ServerRefused);
        }
    }
}
