#![allow(clippy::result_large_err)] // The tungstenite server callback requires this response type.

use super::*;
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use tungstenite::handshake::server::{Request as Upgrade, Response};
use tungstenite::protocol::frame::{
    Frame,
    coding::{Data, OpCode},
};

type Events = mpsc::Receiver<(i32, i32, Option<String>)>;

fn server(run: impl FnOnce(TcpStream) + Send + 'static) -> (Request, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("ws://{}/events?q=one", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        // The listener also has a deadline so a failed dial cannot leave a test waiting.
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let tcp = loop {
            match listener.accept() {
                Ok((tcp, _)) => break tcp,
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(error) => panic!("{error}"),
            }
        };
        tcp.set_nonblocking(false).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        tcp.set_write_timeout(Some(Duration::from_secs(3))).unwrap();
        run(tcp);
    });
    (
        Request {
            url,
            protocols: vec!["silo.events".into(), "ticket.example".into()],
        },
        worker,
    )
}

fn start(request: Request, keep_alive: Duration, reply_limit: Duration) -> (EventsSocket, Events) {
    let (tx, rx) = mpsc::channel();
    let socket = EventsSocket::start_with_timing(request, keep_alive, reply_limit, move |event| {
        let value = match event {
            Event::Opened(protocol) => (0, 0, protocol.map(str::to_owned)),
            Event::Failed(code) => (1, code, None),
            Event::Text(text) => (2, 0, Some(text.to_owned())),
            Event::Ended(code) => (3, code, None),
        };
        let _ = tx.send(value);
    })
    .unwrap();
    (socket, rx)
}

fn next(events: &Events) -> (i32, i32, Option<String>) {
    events.recv_timeout(Duration::from_secs(4)).unwrap()
}

fn accept(tcp: TcpStream, protocol: Option<&'static str>) -> WebSocket<TcpStream> {
    tungstenite::accept_hdr(tcp, |request: &Upgrade, mut response: Response| {
        assert_eq!(request.uri(), "/events?q=one");
        let headers = request.headers();
        assert_eq!(headers.len(), 6);
        assert_eq!(headers["Connection"], "Upgrade");
        assert_eq!(headers["Upgrade"], "websocket");
        assert_eq!(headers["Sec-WebSocket-Version"], "13");
        assert_eq!(headers["Sec-WebSocket-Key"].as_bytes().len(), 24);
        assert_eq!(
            headers["Sec-WebSocket-Protocol"],
            "silo.events, ticket.example"
        );
        assert!(!headers["Host"].is_empty());
        if let Some(protocol) = protocol {
            response
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", protocol.parse().unwrap());
        }
        Ok(response)
    })
    .unwrap()
}

#[test]
fn upgrade_refusals_and_protocol_selection() {
    for status in [401_u16, 403, 503] {
        let (request, server) = server(move |tcp| {
            let result = tungstenite::accept_hdr(tcp, |_: &Upgrade, _: Response| {
                Err(tungstenite::http::Response::builder()
                    .status(status)
                    .body(None)
                    .unwrap())
            });
            assert!(result.is_err());
        });
        let (_socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
        assert_eq!(next(&events), (1, status.into(), None));
        assert!(events.recv().is_err());
        server.join().unwrap();
    }
    for protocol in [None, Some("foreign")] {
        let (request, server) = server(move |tcp| {
            accept(tcp, protocol);
        });
        let (_socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
        if protocol.is_none() {
            assert_eq!(next(&events), (0, 0, None));
            assert_eq!(next(&events), (3, 0, None));
        } else {
            assert_eq!(next(&events), (1, 101, None));
        }
        server.join().unwrap();
    }
}

#[test]
fn messages_pong_and_server_close() {
    let (request, server) = server(|tcp| {
        let mut socket = accept(tcp, Some("silo.events"));
        assert_eq!(socket.read().unwrap(), Message::Text("subscribe".into()));
        socket.send(Message::Binary(vec![1].into())).unwrap();
        socket.send(Message::Ping(vec![2].into())).unwrap();
        assert_eq!(socket.read().unwrap(), Message::Pong(vec![2].into()));
        for (data, payload, last) in [
            (Data::Text, vec![b'a'; MAX_MESSAGE - 1], false),
            (Data::Continue, vec![b'b'], true),
        ] {
            socket
                .send(Message::Frame(Frame::message(
                    payload,
                    OpCode::Data(data),
                    last,
                )))
                .unwrap();
        }
        socket
            .close(Some(CloseFrame {
                code: CloseCode::Policy,
                reason: "".into(),
            }))
            .unwrap();
        assert!(
            matches!(socket.read(), Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Normal)
        );
    });
    let (socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
    assert_eq!(next(&events), (0, 0, Some("silo.events".into())));
    assert!(socket.send("subscribe".into()));
    assert_eq!(
        next(&events),
        (2, 0, Some(format!("{}b", "a".repeat(MAX_MESSAGE - 1))))
    );
    assert_eq!(next(&events), (3, 1008, None));
    assert!(!socket.send("after".into()));
    socket.close();
    drop(socket);
    server.join().unwrap();
}

#[test]
fn a_message_in_two_parts_outlives_the_poll() {
    let (request, server) = server(|tcp| {
        use std::io::Write;
        let mut socket = accept(tcp, Some("silo.events"));
        // One text frame: its header and first letter, and the rest once the reader has timed out twice.
        socket.get_mut().write_all(&[0x81, 5, b'h']).unwrap();
        thread::sleep(POLL * 3);
        socket.get_mut().write_all(b"ello").unwrap();
        assert!(
            matches!(socket.read(), Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Away)
        );
    });
    let (socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
    assert_eq!(next(&events).0, 0);
    assert_eq!(next(&events), (2, 0, Some("hello".into())));
    socket.close();
    assert_eq!(next(&events), (3, 0, None));
    server.join().unwrap();
}

#[test]
fn oversize_empty_close_and_dropped_connection() {
    for expected in [1009, 1005, 0] {
        let (request, server) = server(move |tcp| {
            let mut socket = accept(tcp, Some("silo.events"));
            match expected {
                1009 => {
                    socket
                        .send(Message::Text("a".repeat(MAX_MESSAGE + 1).into()))
                        .unwrap();
                    assert!(
                        matches!(socket.read(), Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Size)
                    );
                }
                1005 => {
                    socket.close(None).unwrap();
                    assert!(
                        matches!(socket.read(), Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Normal)
                    );
                }
                _ => {}
            }
        });
        let (_socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
        assert_eq!(next(&events).0, 0);
        assert_eq!(next(&events), (3, expected, None));
        server.join().unwrap();
    }
}

#[test]
fn keep_alive_times_out_without_a_pong() {
    let (request, server) = server(|tcp| {
        let mut socket = accept(tcp, Some("silo.events"));
        assert!(matches!(socket.read(), Ok(Message::Ping(_))));
        // Read at the transport level so tungstenite cannot flush its automatic pong.
        use std::io::Read;
        assert_eq!(socket.get_mut().read(&mut [0]).unwrap(), 0);
    });
    let (_socket, events) = start(request, POLL, POLL);
    assert_eq!(next(&events).0, 0);
    assert_eq!(next(&events), (3, 0, None));
    server.join().unwrap();
}

#[test]
fn caller_close_and_drop() {
    for free in [false, true] {
        let (request, server) = server(|tcp| {
            let mut socket = accept(tcp, Some("silo.events"));
            assert!(
                matches!(socket.read(), Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Away)
            );
        });
        let (socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
        assert_eq!(next(&events).0, 0);
        if free {
            drop(socket);
        } else {
            socket.close();
        }
        assert_eq!(next(&events), (3, 0, None));
        server.join().unwrap();
    }
}

#[test]
fn caller_close_and_drop_during_upgrade() {
    for free in [false, true] {
        let (seen, upgrade) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let (request, server) = server(move |tcp| {
            let _ = tungstenite::accept_hdr(tcp, |_: &Upgrade, mut response: Response| {
                seen.send(()).unwrap();
                wait.recv_timeout(Duration::from_secs(3)).unwrap();
                response
                    .headers_mut()
                    .insert("Sec-WebSocket-Protocol", "silo.events".parse().unwrap());
                Ok(response)
            });
        });
        let (socket, events) = start(request, KEEP_ALIVE, REPLY_LIMIT);
        upgrade.recv_timeout(Duration::from_secs(3)).unwrap();
        if free {
            drop(socket);
        } else {
            socket.close();
        }
        assert_eq!(next(&events), (1, 0, None));
        release.send(()).unwrap();
        assert!(events.recv().is_err());
        server.join().unwrap();
    }
}
