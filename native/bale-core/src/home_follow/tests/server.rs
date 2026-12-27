//! A server that hands out ticket-1, ticket-2 and so on, and speaks the events socket as a test tells it to.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::sync::{OnceLock, Weak};

use tungstenite::handshake::server::{Request as Upgrade, Response};
use tungstenite::protocol::CloseFrame;
use tungstenite::{Message, WebSocket};

use super::*;
use crate::sign_in::SignIn;
use crate::sign_in::tests::{signed_in, tokens};

pub struct EventsServer {
    pub base: String,
    mints: Arc<AtomicUsize>,
    sockets: Receiver<Socket>,
}

/// One socket that Home opened, from the server's side.
pub struct Socket {
    pub target: String,
    headers: Vec<(String, String)>,
    socket: WebSocket<TcpStream>,
}

impl EventsServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let mints = Arc::new(AtomicUsize::new(0));
        let (opened, sockets) = mpsc::channel();
        let count = Arc::clone(&mints);
        // It ends with the test's process: it waits for the next connection until then.
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                let (count, opened) = (Arc::clone(&count), opened.clone());
                std::thread::spawn(move || serve(connection, &count, &opened));
            }
        });
        Self {
            base,
            mints,
            sockets,
        }
    }

    /// How many tickets it handed out.
    pub fn mints(&self) -> usize {
        self.mints.load(Ordering::Acquire)
    }

    pub fn next(&self) -> Socket {
        self.sockets.recv_timeout(WAIT).expect("a socket")
    }

    pub fn none_waits(&self) -> bool {
        self.sockets.try_recv().is_err()
    }
}

fn serve(mut connection: TcpStream, mints: &AtomicUsize, opened: &Sender<Socket>) {
    connection.set_read_timeout(Some(WAIT)).unwrap();
    let mut start = [0; 5];
    let Ok(5) = connection.peek(&mut start) else {
        return;
    };
    if &start == b"POST " {
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") && connection.read_exact(&mut byte).is_ok() {
            request.push(byte[0]);
        }
        let number = mints.fetch_add(1, Ordering::AcqRel) + 1;
        let ticket = format!(
            r#"{{"ticket":"ticket-{number}","expires_in":30,"max_connection_seconds":300,"protocol":"silo.events.v2"}}"#
        );
        let length = ticket.len();
        _ = write!(
            connection,
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\r\n{ticket}"
        );
        return;
    }
    let (tell, asked) = mpsc::channel();
    let answer = move |request: &Upgrade, mut response: Response| {
        let headers = request.headers().iter();
        let headers =
            headers.map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_owned()));
        _ = tell.send((request.uri().to_string(), headers.collect()));
        let protocol = "silo.events.v2".parse().unwrap();
        response
            .headers_mut()
            .insert("Sec-WebSocket-Protocol", protocol);
        Ok(response)
    };
    if let Ok(socket) = tungstenite::accept_hdr(connection, answer) {
        let (target, headers) = asked.recv().unwrap();
        _ = opened.send(Socket {
            target,
            headers,
            socket,
        });
    }
}

impl Socket {
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        Some(&found.1)
    }

    pub fn send(&mut self, text: &str) {
        self.socket.send(Message::text(text)).unwrap();
    }

    pub fn close(&mut self, code: u16) {
        let frame = CloseFrame {
            code: code.into(),
            reason: "".into(),
        };
        self.socket.close(Some(frame)).unwrap();
        // Until Home has answered: a connection that is dropped with something unread loses the frame.
        while self.socket.read().is_ok() {}
    }

    pub fn read_text(&mut self) -> String {
        self.socket.read().unwrap().into_text().unwrap().to_string()
    }

    /// The code Home closes with; None when the connection just ended.
    pub fn closed_with(&mut self) -> Option<u16> {
        loop {
            match self.socket.read() {
                Ok(Message::Close(frame)) => return frame.map(|frame| frame.code.into()),
                Ok(_) => {}
                Err(tungstenite::Error::Io(error)) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
    }
}

// ---- The login

/// A session of a viewer with [`PROFILE`].
pub fn session(server: &str) -> ApiSession {
    session_of(server, PROFILE, None)
}

/// `renewed`: the profile that acts once the login was renewed.
pub fn session_of(
    server: &str,
    profile: &'static str,
    renewed: Option<&'static str>,
) -> ApiSession {
    let place = Arc::<OnceLock<Weak<SignIn>>>::default();
    let itself = place.clone();
    let session = signed_in(server, move |_| {
        if let Some(sign_in) = itself.get().and_then(Weak::upgrade)
            && let Some(renewed) = renewed
        {
            sign_in.use_profile(Some(renewed.into()), None);
        }
        tokens("new")
    });
    let sign_in = session.sign_in().unwrap();
    sign_in.use_profile(Some(profile.into()), Some("pin-proof".into()));
    place.set(Arc::downgrade(sign_in)).unwrap();
    session
}
