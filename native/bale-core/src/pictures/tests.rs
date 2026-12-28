use super::*;
use crate::catalog::address::Address;
use crate::test_http::{Reply, TestServer};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn store() -> (Folder, Arc<Store>) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Folder(std::env::temp_dir().join(format!(
        "bale-pictures-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    let mut store = Store::open(folder.0.clone()).unwrap();
    let settings = Arc::get_mut(&mut store).unwrap();
    settings.retry_base = Duration::ZERO;
    settings.body_limit = 8;
    (folder, store)
}

fn request(store: &Arc<Store>, url: &str, identity: &str) -> Receiver<Option<PathBuf>> {
    let (send, receive) = channel();
    assert_eq!(
        store.get(
            url,
            identity,
            Box::new(move |path, _| {
                send.send(path.map(Path::to_owned)).unwrap();
            }),
            |_| unreachable!()
        ),
        0
    );
    receive
}

fn result(receive: Receiver<Option<PathBuf>>) -> Option<PathBuf> {
    receive.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn names_match_existing_cache_keys() {
    let identity = "example.invalid/art/revision.png";
    let expected = "F2C4DF41FB496902AC2AF53F18303D69.png";
    assert_eq!(key(identity, "/art/revision.png?expires=1"), expected);
    assert_eq!(key(identity, "/art/revision.PNG?expires=2"), expected);
    assert_ne!(
        key("other.invalid/art/revision.png", "/art/revision.png"),
        expected
    );
    assert_ne!(
        key(
            "example.invalid/art/new-revision.png",
            "/art/new-revision.png"
        ),
        expected
    );
    let avatar = "api.dicebear.com/9.x/bottts/png?seed=";
    assert_ne!(
        key(&format!("{avatar}one"), "/9.x/bottts/png"),
        key(&format!("{avatar}two"), "/9.x/bottts/png")
    );
    for invalid in ["/p", "/p.", "/p.abcde", "/p.ñ", "/p.a_b"] {
        assert!(key(identity, invalid).ends_with(".img"));
    }
}

#[test]
fn a_picture_is_downloaded_once_however_often_its_address_is_signed_again() {
    let (folder, store) = store();
    let server = TestServer::start(|_| Reply::ok(b"picture".to_vec()));
    let signed = |signature| {
        Address::web(&format!("{}/A.WEBP?sig={signature}", server.base)).expect("an address")
    };
    let (first, again) = (signed(1), signed(2));
    let path = result(request(&store, first.url(), first.key())).unwrap();
    assert_eq!(path.parent(), Some(folder.0.as_path()));
    assert_eq!(fs::read(&path).unwrap(), b"picture");
    let found = store.get(
        again.url(),
        again.key(),
        Box::new(|_, _| unreachable!()),
        |found| found == path,
    );
    assert_eq!(found, 1);
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn sixteen_requests_run_together_and_duplicate_waiters_share_the_file() {
    let (_folder, store) = store();
    let (arrived, arrivals) = channel();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let server_gate = gate.clone();
    let server = TestServer::start(move |_| {
        arrived.send(()).unwrap();
        let (lock, ready) = &*server_gate;
        let _ = ready
            .wait_timeout_while(lock.lock().unwrap(), Duration::from_secs(5), |open| !*open)
            .unwrap();
        Reply::ok(vec![1])
    });
    let url = format!("{}/pic.jpg", server.base);
    let first = request(&store, &url, "first");
    let joined = request(&store, &url, "first");
    let rest: Vec<_> = (0..16)
        .map(|i| request(&store, &url, &i.to_string()))
        .collect();
    let target = url.clone();
    let redirect = TestServer::start(move |_| Reply::Full {
        status: 302,
        headers: vec![("Location".into(), target.clone())],
        body: vec![],
    });
    let redirected = request(
        &store,
        &format!(
            "{}/pic.jpg",
            redirect.base.replace("127.0.0.1", "localhost")
        ),
        "another origin",
    );
    for _ in 0..16 {
        arrivals.recv_timeout(Duration::from_secs(5)).unwrap();
    }
    assert!(matches!(
        arrivals.recv_timeout(Duration::from_millis(75)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    let path = result(first).unwrap();
    assert_eq!(result(joined).unwrap(), path);
    assert_eq!(fs::read(path).unwrap(), [1]);
    for receive in rest {
        assert!(result(receive).is_some());
    }
    assert!(result(redirected).is_some());
    assert_eq!(server.requests().len(), 18);
}

#[test]
fn retry_and_refusal_cases() {
    let (_folder, store) = store();
    let attempts = AtomicUsize::new(0);
    let server = TestServer::start(move |req| match req.path() {
        "/missing" => Reply::status(404),
        "/dropped" => Reply::Drop,
        "/flaky" if attempts.fetch_add(1, Ordering::Relaxed) < 2 => Reply::status(500),
        "/limited" if attempts.fetch_add(1, Ordering::Relaxed) == 3 => Reply::Full {
            status: 429,
            headers: vec![("Retry-After".into(), "1".into())],
            body: vec![],
        },
        "/cut" => Reply::Cut {
            status: 200,
            headers: vec![],
            body: vec![1, 2],
            sent: 1,
        },
        "/empty" => Reply::ok(vec![]),
        "/large" => Reply::ok(vec![1; 9]),
        "/text" | "/json" => Reply::Full {
            status: 200,
            headers: vec![(
                "Content-Type".into(),
                if req.path() == "/text" {
                    "Text/Html"
                } else {
                    "application/json; charset=utf-8"
                }
                .into(),
            )],
            body: vec![1],
        },
        _ => Reply::ok(vec![2]),
    });
    for (path, count, ok) in [
        ("/missing", 1, false),
        ("/flaky", 3, true),
        ("/limited", 2, true),
        ("/cut", 3, false),
        ("/dropped", 3, false),
        ("/empty", 1, false),
        ("/large", 1, false),
        ("/text", 1, false),
        ("/json", 1, false),
    ] {
        let start = Instant::now();
        let answer = result(request(&store, &format!("{}{path}", server.base), path));
        assert_eq!(answer.is_some(), ok, "{path}");
        assert_eq!(server.count(|r| r.path() == path), count, "{path}");
        if path == "/limited" {
            assert!(start.elapsed() >= Duration::from_secs(1));
        }
        if !ok {
            let name = key(path, path);
            assert!(!store.folder.join(&name).exists());
            assert!(!store.folder.join(format!("{name}.part")).exists());
        }
    }
}

#[test]
fn redirects_send_bale_user_agent_and_publish_the_target_body() {
    let (_folder, store) = store();
    let other = TestServer::start(|_| Reply::ok(vec![7]));
    let target = format!(
        "{}/image?signature=test",
        other.base.replace("127.0.0.1", "localhost")
    );
    let server = TestServer::start(move |_| Reply::Full {
        status: 302,
        headers: vec![("Location".into(), target.clone())],
        body: vec![],
    });
    let path = result(request(
        &store,
        &format!("{}/pic.jpg", server.base),
        "redirect",
    ))
    .unwrap();
    assert_eq!(fs::read(path).unwrap(), [7]);
    let seen = other.requests();
    assert_eq!(seen[0].target, "/image?signature=test");
    assert!(
        seen[0]
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("user-agent") && value == "Bale")
    );
}

#[test]
fn cache_hits_refresh_only_old_files_and_trim_to_low_water_mark() {
    let (_folder, store) = store();
    let recent = SystemTime::now() - Duration::from_secs(1800);
    let old = SystemTime::now() - 2 * DAY;
    for (name, modified) in [
        (key("cached", "/pic.jpg"), old),
        ("old.jpg".into(), old),
        ("recent.jpg".into(), recent),
        ("stale.part".into(), old),
        ("live.part".into(), recent),
        ("invalid".into(), recent),
    ] {
        let mut file = File::create(store.folder.join(name)).unwrap();
        file.write_all(&[0; 8]).unwrap();
        file.set_modified(modified).unwrap();
    }
    let cached = store.folder.join(key("cached", "/pic.jpg"));
    assert_eq!(
        store.get(
            "http://example.invalid/pic.jpg",
            "cached",
            Box::new(|_, _| unreachable!()),
            |path| path == cached
        ),
        1
    );
    let deadline = Instant::now() + Duration::from_secs(2);
    while age(fs::metadata(&cached).unwrap().modified().unwrap()) > DAY {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let recent_path = store.folder.join("recent.jpg");
    let before = fs::metadata(&recent_path).unwrap().modified().unwrap();
    touch(&recent_path);
    assert_eq!(
        fs::metadata(recent_path).unwrap().modified().unwrap(),
        before
    );
    let _disk = store.disk.lock().unwrap();
    store.clean(false, 24, 16);
    for name in ["old.jpg", "recent.jpg", "stale.part", "invalid"] {
        assert!(!store.folder.join(name).exists());
    }
    assert!(cached.exists());
    assert!(store.folder.join("live.part").exists());
}

#[test]
fn a_hit_on_a_recent_file_starts_no_thread() {
    let (_folder, store) = store();
    let path = store.folder.join(key("recent", "/pic.jpg"));
    fs::write(&path, [1]).unwrap();
    // While this is held, a maintenance thread can't finish before the check.
    let disk = store.disk.lock().unwrap();
    let found = store.get(
        "http://example.invalid/pic.jpg",
        "recent",
        Box::new(|_, _| unreachable!()),
        |found| found == path,
    );
    assert_eq!(found, 1);
    assert!(!store.state.lock().unwrap().maintaining);
    drop(disk);
}

#[test]
fn missing_pictures_are_retried_after_their_negative_cache_expires() {
    let (_folder, mut store) = store();
    Arc::get_mut(&mut store).unwrap().missing_ttl = Duration::ZERO;
    let server = TestServer::start(|_| Reply::status(410));
    let url = format!("{}/missing.jpg", server.base);
    for _ in 0..2 {
        let (send, receive) = channel();
        assert_eq!(
            store.get(
                &url,
                "gone",
                Box::new(move |path, status| {
                    assert!(path.is_none());
                    send.send(status).unwrap();
                }),
                |_| unreachable!()
            ),
            0
        );
        assert_eq!(receive.recv_timeout(Duration::from_secs(5)).unwrap(), 410);
    }
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn an_expired_address_does_not_block_the_next_one() {
    let (_folder, store) = store();
    let server = TestServer::start(|req| {
        if req.target.ends_with("sig=new") {
            Reply::ok(vec![1])
        } else {
            Reply::status(404)
        }
    });
    let (old, new) = (
        format!("{}/art.jpg?sig=old", server.base),
        format!("{}/art.jpg?sig=new", server.base),
    );
    assert!(result(request(&store, &old, "art")).is_none());
    // The refused address is remembered, so it costs no second request.
    let again = store.get(&old, "art", Box::new(|_, _| ()), |_| unreachable!());
    assert_eq!(again, -404);
    assert!(result(request(&store, &new, "art")).is_some());
    assert_eq!(server.requests().len(), 2);
}
