//! One unpooled Silo events connection and its worker.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::{Duration, Instant};

use crate::http::{Pool, with_agent};
use serde::Deserialize;
use tungstenite::client::IntoClientRequest;
use tungstenite::error::{ProtocolError, SubProtocolError};
use tungstenite::protocol::{CloseFrame, Role, WebSocketConfig, frame::coding::CloseCode};
use tungstenite::{Error, HandshakeError, Message, WebSocket};
use ureq::unversioned::transport::{NextTimeout, ShutdownHandle, TransportAdapter};

const MAX_MESSAGE: usize = 64 * 1024;
const POLL: Duration = Duration::from_millis(100);
const KEEP_ALIVE: Duration = Duration::from_secs(20);
const REPLY_LIMIT: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
pub(crate) struct Request {
    pub(crate) url: String,
    pub(crate) protocols: Vec<String>,
}

pub(crate) enum Event<'a> {
    Opened(Option<&'a str>),
    Failed(i32),
    Text(&'a str),
    Ended(i32),
}

pub struct EventsSocket {
    state: Arc<SocketState>,
    send: mpsc::Sender<String>,
}

#[derive(Default)]
struct SocketState {
    closed: AtomicBool,
    connecting: Mutex<Option<Weak<dyn ShutdownHandle>>>,
}

impl SocketState {
    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

impl EventsSocket {
    pub(crate) fn start(
        request: Request,
        event: impl FnMut(Event<'_>) + Send + 'static,
    ) -> io::Result<Self> {
        Self::start_with_timing(request, KEEP_ALIVE, REPLY_LIMIT, event)
    }

    fn start_with_timing(
        request: Request,
        keep_alive: Duration,
        reply_limit: Duration,
        mut event: impl FnMut(Event<'_>) + Send + 'static,
    ) -> io::Result<Self> {
        let state = Arc::new(SocketState::default());
        let worker = state.clone();
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("bale-home-events".into())
            .spawn(move || {
                let mut opened = false;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let connection = connect(&request, &worker);
                    worker.connecting.lock().unwrap().take();
                    let connection = connection?;
                    if worker.is_closed() {
                        return Err(0);
                    }
                    opened = true;
                    match connection {
                        Some((socket, response)) => {
                            event(Event::Opened(
                                response
                                    .headers()
                                    .get("Sec-WebSocket-Protocol")
                                    .and_then(|value| value.to_str().ok()),
                            ));
                            Ok(run(
                                socket,
                                &worker.closed,
                                receive,
                                &mut event,
                                keep_alive,
                                reply_limit,
                            ))
                        }
                        None => {
                            event(Event::Opened(None));
                            Ok(0)
                        }
                    }
                }));
                worker.closed.store(true, Ordering::Release);
                event(match (opened, result) {
                    (true, Ok(Ok(code))) => Event::Ended(code),
                    (true, _) => Event::Ended(0),
                    (false, Ok(Err(status))) => Event::Failed(status),
                    (false, _) => Event::Failed(0),
                });
            })?;
        Ok(Self { state, send })
    }

    pub(crate) fn send(&self, text: String) -> bool {
        !self.state.is_closed() && self.send.send(text).is_ok()
    }

    pub(crate) fn close(&self) {
        self.state.closed.store(true, Ordering::Release);
        let connecting = self
            .state
            .connecting
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(transport) = connecting.and_then(|handle| handle.upgrade()) {
            transport.shutdown();
        }
    }
}

impl Drop for EventsSocket {
    fn drop(&mut self) {
        self.close();
    }
}

type Connection = (
    WebSocket<TransportAdapter>,
    tungstenite::handshake::client::Response,
);

fn connect(request: &Request, state: &Arc<SocketState>) -> Result<Option<Connection>, i32> {
    let (scheme, rest) = request.url.split_once("://").ok_or(0)?;
    let scheme = match scheme {
        "ws" => "http",
        "wss" => "https",
        _ => return Err(0),
    };
    if rest.split('/').next().is_none_or(|host| host.contains('@')) {
        return Err(0);
    }
    let url = format!("{scheme}://{rest}");
    let uri = url.parse().map_err(|_| 0)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    with_agent(Pool::Menus, &url, |agent| {
        upgrade(agent, request, &uri, deadline, state)
    })
    .unwrap_or(Err(0))
}

#[cfg(test)]
pub(crate) fn test_upgrade(agent: &ureq::Agent, url: &str) -> Result<Result<(), i32>, ureq::Error> {
    let uri = url.parse().unwrap();
    let request = Request {
        url: url.replacen("https://", "wss://", 1),
        protocols: vec!["silo.events".into()],
    };
    upgrade(
        agent,
        &request,
        &uri,
        Instant::now() + Duration::from_secs(3),
        &Arc::new(SocketState::default()),
    )
    .map(|result| result.map(|_| ()))
}

fn upgrade(
    agent: &ureq::Agent,
    request: &Request,
    uri: &ureq::http::Uri,
    deadline: Instant,
    state: &Arc<SocketState>,
) -> Result<Result<Option<Connection>, i32>, ureq::Error> {
    if state.is_closed() {
        return Err(ureq::Error::ConnectionFailed);
    }
    let mut upgrade = request
        .url
        .as_str()
        .into_client_request()
        .map_err(|_| ureq::Error::ConnectionFailed)?;
    if !request.protocols.is_empty() {
        upgrade.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            request
                .protocols
                .join(", ")
                .parse()
                .map_err(|_| ureq::Error::ConnectionFailed)?,
        );
    }
    let socket = state.clone();
    let stream = crate::http_connect::dial(agent, uri, deadline, move |handle| {
        let mut connecting = socket.connecting.lock().unwrap();
        if socket.is_closed() {
            return Err(ureq::Error::ConnectionFailed);
        }
        *connecting = Some(handle);
        Ok(())
    })?;
    if state.is_closed() {
        return Err(ureq::Error::ConnectionFailed);
    }
    match tungstenite::client::client_with_config(upgrade, stream, Some(config())) {
        Ok(connection) => Ok(Ok(Some(connection))),
        Err(HandshakeError::Failure(Error::Io(error))) => Err(error.into()),
        Err(HandshakeError::Failure(Error::Http(response))) => {
            Ok(Err(response.status().as_u16().into()))
        }
        Err(HandshakeError::Failure(Error::Protocol(
            ProtocolError::SecWebSocketSubProtocolError(error),
        ))) => {
            // .NET returns an open connection with a null protocol when the header is absent.
            Ok(if error == SubProtocolError::NoSubProtocol {
                Ok(None)
            } else {
                Err(101)
            })
        }
        Err(_) => Ok(Err(0)),
    }
}

fn config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE))
}

fn timeout(stream: &mut TransportAdapter, duration: Duration) {
    stream.set_timeout(NextTimeout {
        after: duration.into(),
        reason: ureq::Timeout::Global,
        ..NextTimeout::default()
    });
}

fn close(socket: &mut WebSocket<TransportAdapter>, code: CloseCode) {
    timeout(socket.get_mut(), Duration::from_secs(1));
    let _ = socket.close(Some(CloseFrame {
        code,
        reason: "".into(),
    }));
}

fn run(
    mut socket: WebSocket<TransportAdapter>,
    closed: &AtomicBool,
    receive: mpsc::Receiver<String>,
    event: &mut impl FnMut(Event<'_>),
    keep_alive: Duration,
    reply_limit: Duration,
) -> i32 {
    let mut activity = Instant::now();
    let mut pinged = false;
    loop {
        if closed.load(Ordering::Acquire) {
            close(&mut socket, CloseCode::Away);
            return 0;
        }
        timeout(socket.get_mut(), POLL);
        if let Ok(text) = receive.try_recv()
            && socket.send(Message::Text(text.into())).is_err()
        {
            return 0;
        }
        if pinged && activity.elapsed() >= reply_limit {
            return 0;
        }
        if !pinged && activity.elapsed() >= keep_alive {
            if socket.send(Message::Ping(Default::default())).is_err() {
                return 0;
            }
            pinged = true;
            activity = Instant::now();
        }
        timeout(socket.get_mut(), POLL);
        match socket.read() {
            Ok(Message::Close(frame)) => {
                // Replace tungstenite's queued echo with the normal close used by Home.
                let mut reply = WebSocket::from_raw_socket(socket.into_inner(), Role::Client, None);
                close(&mut reply, CloseCode::Normal);
                return frame.map_or(1005, |frame| u16::from(frame.code).into());
            }
            Ok(message) => {
                activity = Instant::now();
                pinged = false;
                if let Message::Text(text) = message {
                    event(Event::Text(text.as_str()));
                }
            }
            Err(Error::Io(error))
                if matches!(
                    error
                        .get_ref()
                        .and_then(|error| error.downcast_ref::<ureq::Error>()),
                    Some(ureq::Error::Timeout(_))
                ) => {}
            Err(Error::Capacity(_)) => {
                close(&mut socket, CloseCode::Size);
                return 1009;
            }
            Err(_) => return 0,
        }
    }
}

#[cfg(test)]
mod tests;
