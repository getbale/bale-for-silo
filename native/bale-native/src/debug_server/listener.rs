//! The port that the debug server listens on.

use std::io::Write;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use bale_app::debug_server;
use bale_app::debug_server::request::first_line;
use bale_core::app_log::Level;

use super::Server;
use crate::app_log;

const PORT: u16 = 8790;
/// How long a client may take over the next part of its request, or of the answer.
const PATIENCE: Duration = Duration::from_secs(10);
/// Before the port is asked for again, which Windows may take from an app that sleeps.
const PAUSE: Duration = Duration::from_secs(1);

pub fn start(server: Arc<Server>) {
    let listens = thread::Builder::new()
        .name("debug server".to_owned())
        .spawn(move || listen(&server));
    if let Err(error) = listens {
        failed("Debug server start", &error);
    }
}

fn listen(server: &Arc<Server>) {
    let mut listener = match TcpListener::bind(("0.0.0.0", PORT)) {
        Ok(listener) => listener,
        Err(error) => return failed("Debug server start", &error),
    };
    app_log::info(&format!("Debug server listening on port {PORT}"));
    loop {
        match listener.accept() {
            Ok((client, _)) => serve_beside(client, server),
            Err(error) => {
                failed("Debug server: listening again", &error);
                thread::sleep(PAUSE);
                // One at a time has the port.
                drop(listener);
                listener = loop {
                    match TcpListener::bind(("0.0.0.0", PORT)) {
                        Ok(listener) => break listener,
                        Err(_) => thread::sleep(PAUSE),
                    }
                };
            }
        }
    }
}

fn serve_beside(client: TcpStream, server: &Arc<Server>) {
    let server = Arc::clone(server);
    let serves = thread::Builder::new()
        .name("debug request".to_owned())
        .spawn(move || {
            // Never the request itself, which may have a stream's address in it.
            if let Err(error) = serve(&client, &server) {
                failed("Debug server: failure", &error);
            }
        });
    if let Err(error) = serves {
        failed("Debug server: failure", &error);
    }
}

fn serve(mut client: &TcpStream, server: &Server) -> std::io::Result<()> {
    client.set_read_timeout(Some(PATIENCE))?;
    client.set_write_timeout(Some(PATIENCE))?;
    let line = first_line(client)?;
    let answer = debug_server::answer(&line, server);
    client.write_all(&answer.bytes())?;
    client.shutdown(Shutdown::Write)
}

fn failed(what: &str, error: &std::io::Error) {
    // As an HRESULT of Windows' own errors, which is what the log's readers look up.
    let code = error.raw_os_error().unwrap_or(0) as u32;
    app_log::write(
        Level::Error,
        &format!("{what} 0x{:08X}", 0x8007_0000 | code & 0xFFFF),
    );
}
