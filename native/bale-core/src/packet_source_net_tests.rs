use super::*;
use crate::test_http::{Reply, TestServer};
use std::sync::mpsc;

const ROUTE: &str = "/api/v2/stream/test/";

fn host(server: &TestServer) -> Arc<Host> {
    let host = Arc::new(Host::new(
        Arc::new(AuthClient::new(Vec::new())),
        server.base.clone(),
        format!("{}{ROUTE}list", server.base),
        Policy {
            base_delay_ms: 1,
            max_delay_ms: 1,
            max_attempts: 1,
            ..Policy::WEB
        },
    ));
    host.start();
    host
}

fn open_request(
    host: &Arc<Host>,
    kind: u32,
    uri: &str,
    offset: u64,
    len: u64,
) -> Result<Arc<Request>, i32> {
    let uri = CString::new(uri).unwrap();
    let descriptor = NetRequest {
        size: size_of::<NetRequest>() as u32,
        kind,
        uri: uri.as_ptr(),
        offset,
        len,
        sequence: 0,
        reserved: [0; 2],
    };
    let net = Host::net(Arc::as_ptr(host));
    let mut stream = std::ptr::null_mut();
    // SAFETY: all descriptors and ctx live through open, and stream is writable.
    let status = unsafe { (net.open)(net.ctx, &descriptor, &mut stream) };
    if status == 0 {
        assert!(!stream.is_null());
        // SAFETY: the successful callback gave the caller one owning reference.
        Ok(unsafe { Arc::from_raw(stream.cast::<Request>()) })
    } else {
        assert!(stream.is_null());
        Err(status)
    }
}

fn read_request(request: &Request, data: &mut [u8]) -> i64 {
    // SAFETY: the stream and out bytes are live throughout the call.
    unsafe {
        read(
            std::ptr::null_mut(),
            std::ptr::from_ref(request).cast_mut().cast(),
            data.as_mut_ptr(),
            data.len() as u64,
        )
    }
}

fn wait_for_callback(host: &Host) {
    let started = Instant::now();
    while host.waiting.load(Ordering::Acquire) == 0 {
        assert!(started.elapsed() < Duration::from_secs(1));
        std::thread::yield_now();
    }
}

fn close_request(request: Arc<Request>) {
    // SAFETY: pass the reference returned by open back to the close callback once.
    unsafe {
        close(
            std::ptr::null_mut(),
            Arc::into_raw(request).cast_mut().cast(),
        )
    }
}

fn drain(request: &Request) -> (Vec<u8>, i64) {
    let mut bytes = Vec::new();
    let mut data = [0; 8192];
    loop {
        let count = read_request(request, &mut data);
        if count <= 0 {
            return (bytes, count);
        }
        bytes.extend_from_slice(&data[..count as usize]);
    }
}

#[test]
fn redirects_expose_the_final_list_uri_and_foreign_resources_are_refused() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|req| {
        if req.path().ends_with("/list") {
            Reply::Full {
                status: 302,
                headers: vec![("Location".into(), format!("{ROUTE}final"))],
                body: vec![],
            }
        } else {
            Reply::ok(vec![42])
        }
    });
    let host = host(&server);
    let request = open_request(&host, LIST, &host.playlist, 0, u64::MAX).unwrap();
    // SAFETY: the request owns the URI and stays live throughout the assertion.
    let actual = unsafe {
        CStr::from_ptr(final_uri(
            std::ptr::null_mut(),
            Arc::as_ptr(&request).cast_mut().cast(),
        ))
    };
    assert!(actual.to_bytes().ends_with(b"/final"));
    assert_eq!(drain(&request), (vec![42], 0));
    close_request(request);
    assert_eq!(
        open_request(&host, MEDIA, "/foreign", 0, u64::MAX).err(),
        Some(-110)
    );
    assert_eq!(server.count(|_| true), 2);
}

#[test]
fn media_opens_before_headers_and_interrupt_survives_reset() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let resume_rx = Mutex::new(resume_rx);
    let server = TestServer::start(move |req| {
        if req.path().ends_with("/silent") {
            let _ = entered_tx.send(());
            let _ = lock(&resume_rx).recv_timeout(Duration::from_secs(3));
        }
        Reply::ok(vec![17])
    });
    let host = host(&server);
    let started = Instant::now();
    let request = open_request(&host, MEDIA, "silent", 0, u64::MAX).unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let request = &request;
        scope.spawn(move || tx.send(read_request(request, &mut [0])).unwrap());
        wait_for_callback(&host);
        {
            let mut signal = lock(&host.signal);
            signal.interrupted = true;
            signal.generation += 1;
            host.changed.notify_all();
            signal.interrupted = false;
        }
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), -1);
    });
    let started = Instant::now();
    close_request(request);
    assert!(started.elapsed() < Duration::from_secs(1));
    resume_tx.send(()).unwrap();

    let request = open_request(&host, MEDIA, "next", 0, u64::MAX).unwrap();
    assert_eq!(drain(&request), (vec![17], 0));
    close_request(request);
}

#[test]
fn interrupt_and_close_wake_a_request_with_headers_and_no_body_bytes() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let resume_rx = Mutex::new(Some(resume_rx));
    let server = TestServer::start(move |_| Reply::PausedBody {
        body: vec![53],
        ready: ready_tx.clone(),
        resume: lock(&resume_rx).take().unwrap(),
    });
    let host = host(&server);
    // LIST open waits for headers, so the callback below can only be waiting for the body.
    let request = open_request(&host, LIST, &host.playlist, 0, u64::MAX).unwrap();
    ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let request = &request;
        scope.spawn(move || tx.send(read_request(request, &mut [0])).unwrap());
        wait_for_callback(&host);
        host.interrupt(true);
        host.interrupt(false);
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), -1);
    });
    let started = Instant::now();
    close_request(request);
    assert!(started.elapsed() < Duration::from_secs(1));
    resume_tx.send(()).unwrap();
}

#[test]
fn range_responses_slice_the_body_and_count_downloaded_bytes() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    for honors_range in [true, false] {
        let server = TestServer::start(move |req| {
            if honors_range {
                Reply::ranged(&[1, 2, 3, 4, 5], req.range.as_deref())
            } else {
                Reply::ok(vec![1, 2, 3, 4, 5])
            }
        });
        let host = host(&server);
        let request = open_request(&host, MEDIA, "segment", 1, 3).unwrap();
        assert_eq!(drain(&request), (vec![2, 3, 4], 0));
        assert_eq!(
            host.stats().downloaded_bytes,
            if honors_range { 3 } else { 4 }
        );
        close_request(request);
    }
}

#[test]
fn a_cut_body_resumes_only_after_open_and_the_budget_is_shared() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    for opened in [false, true] {
        let calls = AtomicU64::new(0);
        let server = TestServer::start(move |req| {
            let body = vec![1, 2, 3, 4];
            if req.path().ends_with("/failed") {
                return Reply::status(500);
            }
            if calls.fetch_add(1, Ordering::Relaxed) == 0 {
                Reply::Cut {
                    status: 200,
                    headers: vec![],
                    body,
                    sent: 2,
                }
            } else {
                Reply::ok(body)
            }
        });
        let host = host(&server);
        if opened {
            host.opened();
        }
        let request = open_request(&host, MEDIA, "segment", 0, u64::MAX).unwrap();
        let (bytes, end) = drain(&request);
        if opened {
            assert_eq!((bytes, end), (vec![1, 2, 3, 4], 0));
            let failed = open_request(&host, MEDIA, "failed", 0, u64::MAX).unwrap();
            assert_eq!(drain(&failed).1, -1500);
            assert_eq!(server.count(|req| req.path().ends_with("/failed")), 1);
            close_request(failed);
        } else {
            assert_eq!((bytes, end), (vec![1, 2], i64::from(NETWORK.code)));
            assert_eq!(server.count(|_| true), 1);
        }
        close_request(request);
    }
}

#[test]
fn a_full_queue_stops_the_worker_at_one_mebibyte() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(vec![7; CAPACITY + CHUNK_SIZE]));
    let host = host(&server);
    let request = open_request(&host, MEDIA, "segment", 0, u64::MAX).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut signal = lock(&host.signal);
    while lock(&request.buffer).bytes.len() < CAPACITY {
        assert!(Instant::now() < deadline);
        signal = host
            .changed
            .wait_timeout(signal, Duration::from_millis(50))
            .unwrap()
            .0;
    }
    assert_eq!(host.stats().downloaded_bytes, CAPACITY as u64);
    drop(signal);
    let (bytes, end) = drain(&request);
    assert_eq!(bytes.len(), CAPACITY + CHUNK_SIZE);
    assert_eq!(end, 0);
    close_request(request);
}

#[test]
fn unauthorized_refreshes_once_and_client_close_removes_the_callback() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let calls = AtomicU64::new(0);
    let server = TestServer::start(move |_| {
        if calls.fetch_add(1, Ordering::Relaxed) == 0 {
            Reply::status(401)
        } else {
            Reply::ok(vec![29])
        }
    });
    let host = host(&server);
    let refreshed = Arc::new(AtomicU64::new(0));
    let client = Arc::downgrade(&host.client);
    let count = refreshed.clone();
    assert!(host.client.set_refresher(Box::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        client.upgrade().unwrap().set_headers(vec![]);
    })));
    let request = open_request(&host, MEDIA, "segment", 0, u64::MAX).unwrap();
    assert_eq!(drain(&request), (vec![29], 0));
    assert_eq!(refreshed.load(Ordering::Relaxed), 1);
    close_request(request);
    host.close();
    assert_eq!(
        open_request(&host, MEDIA, "segment", 0, u64::MAX).err(),
        Some(-1)
    );
    assert!(
        !host
            .client
            .set_refresher(Box::new(|_| panic!("late refresh")))
    );
}

#[test]
fn a_401_arriving_after_close_cannot_call_the_owner() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let resume_rx = Mutex::new(resume_rx);
    let server = TestServer::start(move |_| {
        entered_tx.send(()).unwrap();
        let _ = lock(&resume_rx).recv_timeout(Duration::from_secs(3));
        Reply::status(401)
    });
    let host = host(&server);
    let refreshed = Arc::new(AtomicU64::new(0));
    let count = refreshed.clone();
    assert!(host.client.set_refresher(Box::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
    })));
    let request = open_request(&host, MEDIA, "segment", 0, u64::MAX).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    host.close();
    resume_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut signal = lock(&host.signal);
    while lock(&request.buffer).end.is_none() {
        assert!(Instant::now() < deadline);
        signal = host
            .changed
            .wait_timeout(signal, Duration::from_millis(50))
            .unwrap()
            .0;
    }
    drop(signal);
    assert_eq!(refreshed.load(Ordering::Relaxed), 0);
    assert_eq!(server.count(|_| true), 1);
    close_request(request);
}

#[test]
fn a_stream_with_no_call_pending_reads_on_after_an_interrupt() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let server = TestServer::start(|_| Reply::ok(vec![7; CAPACITY + CHUNK_SIZE]));
    let host = host(&server);
    let request = open_request(&host, MEDIA, "segment", 0, u64::MAX).unwrap();
    assert_eq!(read_request(&request, &mut [0]), 1);
    host.interrupt(true);
    assert_eq!(read_request(&request, &mut [0]), -1);
    host.interrupt(false);
    let (bytes, end) = drain(&request);
    assert_eq!((bytes.len(), end), (CAPACITY + CHUNK_SIZE - 1, 0));
    close_request(request);
}

#[test]
fn a_cut_list_that_grew_meanwhile_is_read_again_from_its_start() {
    #[cfg(feature = "debug-probes")]
    let _faults = media_fault::tests::exclusive();
    let calls = AtomicU64::new(0);
    let server = TestServer::start(move |_| {
        if calls.fetch_add(1, Ordering::Relaxed) == 0 {
            Reply::Cut {
                status: 200,
                headers: vec![],
                body: vec![1, 2, 3, 4],
                sent: 2,
            }
        } else {
            Reply::ok(vec![5, 6, 7, 8, 9])
        }
    });
    let host = host(&server);
    host.opened();
    let request = open_request(&host, LIST, &host.playlist, 0, u64::MAX).unwrap();
    assert_eq!(drain(&request), (vec![5, 6, 7, 8, 9], 0));
    close_request(request);
}
