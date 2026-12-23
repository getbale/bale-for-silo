//! The connection speed test's download: one GET on the same connections as the video, its bytes counted by
//! `SpeedMeter` as they arrive and dropped. `PlaybackClient.RunSpeedTestAsync` asks for it with a request's
//! `speed_test` and reads the report from the answer's body.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use crate::http_request::{self, Failure, Request, Response};
use crate::meters::{SpeedMeter, SpeedResult};

#[derive(Clone, Copy, serde::Deserialize)]
pub(crate) struct SpeedTest {
    pub quick: bool,
    pub target_kbps: Option<i32>,
    /// A test whose first byte takes longer measures nothing.
    pub first_byte_ms: u64,
}

enum Event {
    Head {
        status: u16,
        headers: Vec<(String, String)>,
    },
    Bytes {
        at: Instant,
        count: usize,
    },
    End {
        at: Instant,
    },
}

/// An answer other than 2xx comes back as it is, without a body. The clock starts at the first body byte. A dropped
/// connection, a body shorter than its Content-Length and a missing first byte are failures, never a slow reading.
pub(crate) fn run(request: Request, cancel: &AtomicBool) -> Result<Response, Failure> {
    let test = request.speed_test.ok_or(Failure::Other)?;
    let mut meter = SpeedMeter::new(test.quick, test.target_kbps);
    let limit = Duration::from_millis(meter.limit_ms().unsigned_abs());
    let first_byte = Duration::from_millis(test.first_byte_ms);
    // Reading on a thread of its own ends the test on time when the connection goes silent. That thread stops at the
    // next bytes after this function returned, at the latest with its own limit.
    let (sender, events) = sync_channel(64);
    let deadline = Instant::now() + first_byte;
    std::thread::Builder::new()
        .name("bale-speed-test".into())
        .spawn(move || {
            let limit = first_byte + limit + Duration::from_secs(1);
            if let Err(failure) = download(&request, limit, &sender) {
                let _ = sender.send(Err(failure));
            }
        })
        .map_err(|_| Failure::Other)?;

    let Event::Head { status, headers } =
        next(&events, deadline, cancel)?.ok_or(Failure::Timeout)?
    else {
        return Err(Failure::Other);
    };
    let answer = |body| {
        Ok(Response {
            status,
            version: 11,
            headers,
            body,
            truncated: false,
        })
    };
    if !(200..300).contains(&status) {
        return answer(Vec::new());
    }
    let result = match next(&events, deadline, cancel)?.ok_or(Failure::Timeout)? {
        Event::Bytes { at, count } => {
            meter.add(0, count as i64);
            measure(&mut meter, &events, at, limit, cancel)?
        }
        _ => None,
    };
    answer(report(&meter, result)?)
}

fn measure(
    meter: &mut SpeedMeter,
    events: &Receiver<Result<Event, Failure>>,
    start: Instant,
    limit: Duration,
    cancel: &AtomicBool,
) -> Result<Option<SpeedResult>, Failure> {
    let elapsed = |at: Instant| at.saturating_duration_since(start).as_millis() as i64;
    loop {
        match next(events, start + limit, cancel)? {
            Some(Event::Bytes { at, count }) => {
                let now = elapsed(at);
                if let Some(stop) = meter.stop_at(now).filter(|&stop| stop <= now) {
                    return Ok(meter.result(stop, None));
                }
                meter.add(now, count as i64);
            }
            Some(Event::End { at }) => {
                let now = elapsed(at);
                let stop = meter.stop_at(now).unwrap_or(now);
                return Ok(meter.result(stop, Some(now)));
            }
            Some(Event::Head { .. }) => return Err(Failure::Other),
            // Silent windows count too: the test stops on this clock, not with the next bytes.
            None => {
                let limit = meter.limit_ms();
                let stop = meter.stop_at(limit).unwrap_or(limit);
                return Ok(meter.result(stop, None));
            }
        }
    }
}

/// The next event, or None once `deadline` has passed without one.
fn next(
    events: &Receiver<Result<Event, Failure>>,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Option<Event>, Failure> {
    const CANCEL_CHECK: Duration = Duration::from_millis(100);
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left.min(CANCEL_CHECK)) {
            Ok(event) => return event.map(Some),
            Err(RecvTimeoutError::Timeout) if left > CANCEL_CHECK => {}
            Err(RecvTimeoutError::Timeout) => return Ok(None),
            Err(RecvTimeoutError::Disconnected) => return Err(Failure::Other),
        }
    }
}

/// Returns early without an error once nobody listens any more.
fn download(
    request: &Request,
    limit: Duration,
    events: &SyncSender<Result<Event, Failure>>,
) -> Result<(), Failure> {
    let send = || http_request::send(request, &[], limit).map_err(http_request::classify);
    // The server may have closed the pooled connection just now: ask once more, as every GET does.
    let response = send().or_else(|failure| match failure {
        Failure::Lost => send(),
        failure => Err(failure),
    })?;
    let (parts, body) = response.into_parts();
    let retry_after = parts.headers.get("retry-after");
    let head = Event::Head {
        status: parts.status.as_u16(),
        headers: retry_after
            .and_then(|value| value.to_str().ok())
            .map(|value| ("retry-after".to_owned(), value.to_owned()))
            .into_iter()
            .collect(),
    };
    if events.send(Ok(head)).is_err() {
        return Ok(());
    }
    let mut left = body.content_length();
    let mut body = body.into_with_config().limit(u64::MAX).reader();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let count = body.read(&mut buffer).map_err(|_| Failure::Lost)?;
        let at = Instant::now();
        let event = if count > 0 {
            left = left.map(|left| left.saturating_sub(count as u64));
            Event::Bytes { at, count }
        } else if left.is_none_or(|left| left == 0) {
            Event::End { at }
        } else {
            return Err(Failure::Lost);
        };
        if events.send(Ok(event)).is_err() || count == 0 {
            return Ok(());
        }
    }
}

fn report(meter: &SpeedMeter, result: Option<SpeedResult>) -> Result<Vec<u8>, Failure> {
    let result = result.map(|result| {
        serde_json::json!({
            "kbps": result.kbps,
            "lower_bound": result.lower_bound != 0,
            "bytes": result.bytes,
            "duration_ms": result.duration_ms,
        })
    });
    let report = serde_json::json!({ "result": result, "window_kbps": meter.window_kbps() });
    serde_json::to_vec(&report).map_err(|_| Failure::Other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};
    use serde_json::{Value, json};

    /// Asked for as C# asks for it.
    fn test(url: &str, quick: bool, target_kbps: Option<i32>, first_byte_ms: u64) -> Request {
        serde_json::from_value(json!({
            "method": "GET", "url": url, "headers": [["Accept-Encoding", "identity"]],
            "timeout_ms": 1, "max_body": 1, "truncate": false,
            "speed_test": {
                "quick": quick, "target_kbps": target_kbps, "first_byte_ms": first_byte_ms,
            },
        }))
        .unwrap()
    }

    fn quick(server: &TestServer) -> Result<Response, Failure> {
        let request = test(&server.base, true, None, 5_000);
        run(request, &AtomicBool::new(false))
    }

    fn body(response: &Response) -> Value {
        serde_json::from_slice(&response.body).unwrap()
    }

    #[test]
    fn a_whole_probe_is_measured_and_dropped() {
        let bytes = crate::meters::QUICK_BYTES as usize;
        let server = TestServer::start(move |_| Reply::ok(vec![7; bytes]));
        let response = quick(&server).unwrap();
        assert_eq!(response.status, 200);
        let report = body(&response);
        assert!(report["result"]["kbps"].as_i64().unwrap() > 10_000);
        assert!(!report["window_kbps"].as_array().unwrap().is_empty());
        let sent = &server.requests()[0];
        assert!(sent.headers.iter().any(
            |(name, value)| name.eq_ignore_ascii_case("accept-encoding") && value == "identity"
        ));
    }

    #[test]
    fn a_refusal_keeps_its_status_and_wait() {
        let server = TestServer::start(|_| Reply::Full {
            status: 429,
            headers: vec![("Retry-After".into(), "7".into())],
            body: Vec::from(b"busy"),
        });
        let response = quick(&server).unwrap();
        assert_eq!(response.status, 429);
        assert_eq!(response.header("retry-after"), Some("7"));
        assert!(response.body.is_empty());
    }

    #[test]
    fn a_short_or_empty_body_measures_nothing() {
        let server = TestServer::start(|_| Reply::Cut {
            status: 200,
            headers: Vec::new(),
            body: vec![7; 4 * 1024 * 1024],
            sent: 2 * 1024 * 1024,
        });
        assert!(matches!(quick(&server), Err(Failure::Lost)));
        // Complete, but far less than was asked for.
        let server = TestServer::start(|_| Reply::ok(vec![7; 1024]));
        assert_eq!(body(&quick(&server).unwrap())["result"], Value::Null);
        let server = TestServer::start(|_| Reply::ok(Vec::new()));
        assert_eq!(body(&quick(&server).unwrap())["result"], Value::Null);
    }

    #[test]
    fn a_silent_connection_ends_on_time() {
        // The first half arrives, then nothing: the windows after it count at zero.
        let server = stalling(16 * 1024 * 1024);
        let start = Instant::now();
        let report = body(&quick(&server).unwrap());
        let took = start.elapsed();
        assert!(took >= Duration::from_secs(3), "{took:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
        assert_eq!(report["result"], Value::Null);
        assert!(report["window_kbps"][0].as_i64().unwrap() > 0);
    }

    #[test]
    fn a_missing_first_byte_and_a_cancelled_test_end_early() {
        let server = stalling(0);
        let start = Instant::now();
        let request = test(&server.base, true, None, 300);
        assert!(matches!(
            run(request, &AtomicBool::new(false)),
            Err(Failure::Timeout)
        ));
        let request = test(&server.base, false, None, 60_000);
        let cancel = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                cancel.store(true, Ordering::Release);
            });
            assert!(matches!(run(request, &cancel), Err(Failure::Cancelled)));
        });
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    /// Sends `sent` bytes of a larger body and then nothing more.
    fn stalling(sent: usize) -> TestServer {
        TestServer::start(move |_| Reply::Stalled {
            body: vec![7; 2 * sent + 1],
            sent,
            hold: Duration::from_secs(10),
        })
    }
}
