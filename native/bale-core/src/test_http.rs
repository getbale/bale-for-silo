//! A loopback HTTP/1.1 server for the media stream tests (range_stream.rs, hls.rs): keep-alive, byte
//! ranges and scripted faults, so the streams run their real ureq requests against it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// One request: its target (path and query), Range header and every header.
#[derive(Debug, Clone)]
pub struct Request {
    /// Counts the server's connections from 0, so a test can see a reused one.
    pub connection: usize,
    pub method: String,
    pub body: Vec<u8>,
    pub target: String,
    pub range: Option<String>,
    pub headers: Vec<(String, String)>,
}

#[allow(dead_code)] // The HLS tests read the path.
impl Request {
    /// The target without its query.
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }
}

/// How the server answers one request.
pub enum Reply {
    Full {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// A 200 with the body in one chunk; the chunk that ends it is written separately.
    Chunked {
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// Headers that promise the whole body, then only `sent` bytes, and the connection closes.
    Cut {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        sent: usize,
    },
    /// Headers that promise the whole body, then only `sent` bytes and silence for `hold`.
    Stalled {
        body: Vec<u8>,
        sent: usize,
        hold: Duration,
    },
    /// Headers arrive immediately, then the body waits for the test to release it.
    PausedBody {
        body: Vec<u8>,
        ready: std::sync::mpsc::Sender<()>,
        resume: std::sync::mpsc::Receiver<()>,
    },
    /// A 206's head and its first `sent` bytes, then the rest once the test sends (or drops its end).
    Held {
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        sent: usize,
        resume: std::sync::mpsc::Receiver<()>,
    },
    /// The connection closes without an answer.
    Drop,
    /// The status line and part of the headers arrive before the connection closes.
    PartialHead,
}

impl Reply {
    pub fn ok(body: Vec<u8>) -> Reply {
        Reply::Full {
            status: 200,
            headers: Vec::new(),
            body,
        }
    }

    pub fn status(status: u16) -> Reply {
        Reply::Full {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// `payload` as a server with byte ranges answers `range` (`bytes=a-b`, `bytes=a-` or, for its last bytes, `bytes=-n`).
    pub fn ranged(payload: &[u8], range: Option<&str>) -> Reply {
        let Some((from, to)) = range
            .and_then(|r| r.strip_prefix("bytes="))
            .and_then(|r| r.split_once('-'))
        else {
            return Reply::ok(payload.to_vec());
        };
        let total = payload.len();
        let last = to.parse::<usize>().ok();
        let (start, end) = match from.parse::<usize>() {
            Ok(start) => (start, last.map_or(total - 1, |end| end.min(total - 1))),
            Err(_) => (total.saturating_sub(last.unwrap_or(total)), total - 1),
        };
        Reply::Full {
            status: 206,
            headers: vec![(
                "Content-Range".into(),
                format!("bytes {start}-{end}/{total}"),
            )],
            body: payload[start..=end].to_vec(),
        }
    }
}

type Handler = dyn Fn(&Request) -> Reply + Send + Sync;

pub struct TestServer {
    pub base: String,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl TestServer {
    pub fn start(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("local address"));
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let handler: Arc<Handler> = Arc::new(handler);
        let (accept_stop, accept_requests) = (stop.clone(), requests.clone());
        std::thread::spawn(move || {
            for (number, connection) in listener.incoming().enumerate() {
                if accept_stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(connection) = connection else { continue };
                let (handler, requests) = (handler.clone(), accept_requests.clone());
                std::thread::spawn(move || serve(number, connection, &*handler, &requests));
            }
        });
        TestServer {
            base,
            stop,
            requests,
        }
    }

    /// Every request so far, in arrival order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn count(&self, matches: impl Fn(&Request) -> bool) -> usize {
        self.requests().iter().filter(|r| matches(r)).count()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
    }
}

fn serve(number: usize, connection: TcpStream, handler: &Handler, requests: &Mutex<Vec<Request>>) {
    let _ = connection.set_read_timeout(Some(Duration::from_secs(30)));
    // Head and body are written apart: without this the second waits some 40 ms for the client to confirm the first.
    let _ = connection.set_nodelay(true);
    let Ok(mut writer) = connection.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(connection);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut request_line = line.split(' ');
        let method = request_line.next().unwrap_or_default().to_owned();
        let target = request_line.next().unwrap_or("/").to_owned();
        let mut range = None;
        let mut headers = Vec::new();
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                if name.trim().eq_ignore_ascii_case("range") {
                    range = Some(value.trim().to_owned());
                }
                headers.push((name.trim().to_owned(), value.trim().to_owned()));
            }
        }
        let length = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let request = Request {
            connection: number,
            method,
            body,
            target,
            range,
            headers,
        };
        requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.clone());
        let keep = match handler(&request) {
            Reply::Full {
                status,
                headers,
                body,
            } => write(&mut writer, status, &headers, &body, body.len()),
            Reply::Chunked { headers, body } => write_chunked(&mut writer, &headers, &body),
            Reply::Cut {
                status,
                headers,
                body,
                sent,
            } => {
                write(&mut writer, status, &headers, &body, sent);
                false
            }
            Reply::Stalled { body, sent, hold } => {
                write(&mut writer, 200, &[], &body, sent);
                std::thread::sleep(hold);
                false
            }
            Reply::PausedBody {
                body,
                ready,
                resume,
            } => {
                let _ = write(&mut writer, 200, &[], &body, 0);
                let _ = ready.send(());
                let _ = resume.recv_timeout(Duration::from_secs(3));
                writer.write_all(&body).is_ok()
            }
            Reply::Held {
                headers,
                body,
                sent,
                resume,
            } => {
                write(&mut writer, 206, &headers, &body, sent);
                let _ = resume.recv_timeout(Duration::from_secs(10));
                writer.write_all(&body[sent..]).is_ok()
            }
            Reply::Drop => false,
            Reply::PartialHead => {
                let _ = writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Len");
                false
            }
        };
        if !keep {
            return;
        }
    }
}

/// Writes the head for all of `body` and its first `sent` bytes; false when the connection must close.
fn write(
    writer: &mut TcpStream,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    sent: usize,
) -> bool {
    let mut head = format!(
        "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    writer.write_all(head.as_bytes()).is_ok()
        && writer.write_all(&body[..sent.min(body.len())]).is_ok()
        && writer.flush().is_ok()
        && sent >= body.len()
}

fn write_chunked(writer: &mut TcpStream, headers: &[(String, String)], body: &[u8]) -> bool {
    let mut head = String::from("HTTP/1.1 200 Test\r\nTransfer-Encoding: chunked\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!("\r\n{:x}\r\n", body.len()));
    let sent = writer.write_all(head.as_bytes()).is_ok()
        && writer.write_all(body).is_ok()
        && writer.write_all(b"\r\n").is_ok()
        && writer.flush().is_ok();
    // The client sees the whole content before it sees that the body has ended.
    std::thread::sleep(Duration::from_millis(20));
    sent && writer.write_all(b"0\r\n\r\n").is_ok()
}
