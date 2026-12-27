//! The search's thread, and the questions to a server.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use super::*;
use crate::test_http::{Reply, TestServer};

const SOON: Duration = Duration::from_secs(10);

/// What the search does with its browser.
enum Browsing {
    Started(Hear),
    Stopped,
}

/// A browser that the test speaks for. It fails to start as often as `failures` says.
struct Browser {
    tell: Sender<Browsing>,
    failures: u32,
}

impl Browse for Browser {
    fn start(&mut self, hear: Hear) -> Result<(), String> {
        if self.failures > 0 {
            self.failures -= 1;
            return Err("hr=0x80004005".into());
        }
        self.tell.send(Browsing::Started(hear)).unwrap();
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        _ = self.tell.send(Browsing::Stopped);
        Ok(())
    }
}

struct Visit {
    search: Option<LanSearch>,
    browser: Receiver<Browsing>,
    told: Receiver<Told>,
}

fn visit(
    failures: u32,
    ask: impl Fn(&Candidate, &Stop) -> Option<FoundServer> + Send + Sync + 'static,
) -> Visit {
    let (tell, browser) = mpsc::channel();
    let (say, told) = mpsc::channel();
    let search = LanSearch::run(
        move || Browser { tell, failures },
        Arc::new(ask),
        move |news| _ = say.send(news),
    );
    Visit {
        search: Some(search.unwrap()),
        browser,
        told,
    }
}

impl Visit {
    fn browses(&self) -> Hear {
        match self.browser.recv_timeout(SOON).unwrap() {
            Browsing::Started(hear) => hear,
            Browsing::Stopped => panic!("it stopped"),
        }
    }

    fn note(&self) -> String {
        match self.told.recv_timeout(SOON).unwrap() {
            Told::Note(text) => text,
            Told::Servers(servers) => panic!("{servers:?}"),
        }
    }

    fn servers(&self) -> Vec<FoundServer> {
        loop {
            if let Told::Servers(servers) = self.told.recv_timeout(SOON).unwrap() {
                return servers;
            }
        }
    }
}

fn device() -> Device {
    Device {
        key: "a".into(),
        name: "Device".into(),
        text: Some(vec!["id=silo".into()]),
        addresses: Some(vec!["192.0.2.10".into()]),
        port: Some(8090),
    }
}

fn silo(candidate: &Candidate) -> FoundServer {
    FoundServer {
        id: candidate.id.clone(),
        name: "Cinema".into(),
        address: candidate.origins[0].clone(),
    }
}

#[test]
fn what_announces_itself_is_asked_and_listed() {
    let visit = visit(0, |candidate, _| Some(silo(candidate)));
    let hear = visit.browses();
    assert_eq!(visit.note(), "LAN browse started service=silo");
    hear(Heard::Device(device()));
    assert_eq!(visit.servers(), []);
    assert_eq!(visit.note(), "LAN candidate confirmed=true misses=0");
    assert_eq!(visit.servers()[0].address, "http://192.0.2.10:8090");
}

#[test]
fn a_browse_that_failed_or_ended_counts_no_more() {
    let visit = visit(1, |candidate, _| Some(silo(candidate)));
    assert_eq!(visit.note(), "LAN browse unavailable hr=0x80004005");
    // Two seconds later.
    assert!(matches!(
        visit.browser.recv_timeout(SOON),
        Ok(Browsing::Stopped)
    ));
    let first = visit.browses();
    assert_eq!(visit.servers(), []);
    assert_eq!(visit.note(), "LAN browse started service=silo");
    first(Heard::Enumerated);
    assert_eq!(visit.note(), "LAN browse enumeration complete");
}

#[test]
fn the_end_of_the_search_ends_its_questions() {
    let (asked, asks) = mpsc::channel();
    let asked = Mutex::new(asked);
    let mut visit = visit(0, move |_, stop| {
        asked.lock().unwrap().send(true).unwrap();
        while stop.wait(SOON) {}
        asked.lock().unwrap().send(false).unwrap();
        None
    });
    let hear = visit.browses();
    hear(Heard::Device(device()));
    assert_eq!(asks.recv_timeout(SOON), Ok(true));
    visit.search = None;
    assert_eq!(asks.recv_timeout(SOON), Ok(false));
    assert!(matches!(
        visit.browser.recv_timeout(SOON),
        Ok(Browsing::Stopped)
    ));
    // Whatever is still heard, nothing follows its last word.
    hear(Heard::Device(device()));
    let told: Vec<_> = visit.told.iter().collect();
    let last = told.last();
    assert!(
        matches!(last, Some(Told::Note(text)) if text == "LAN browse stopped; visit discarded")
    );
}

#[test]
fn a_question_that_breaks_down_is_no_answer() {
    let visit = visit(0, |_, _| panic!("a test of a question that breaks down"));
    let hear = visit.browses();
    for key in ["a", "b", "c", "d", "e"] {
        let key = key.to_owned();
        hear(Heard::Device(Device { key, ..device() }));
    }
    // All five get their two attempts, so none kept its place.
    let mut misses = 0;
    while misses < 5 {
        misses += u32::from(visit.told.recv_timeout(SOON).unwrap().is_miss());
    }
}

impl Told {
    fn is_miss(&self) -> bool {
        matches!(self, Told::Note(text) if text.contains("confirmed=false"))
    }
}

// ---- The questions

fn candidate(origins: &[&TestServer]) -> Candidate {
    Candidate {
        ticket: 1,
        id: "silo".into(),
        name: "Living room".into(),
        origins: origins.iter().map(|server| server.base.clone()).collect(),
    }
}

/// A server with this identity and this name, as JSON.
fn says(identity: &'static str, name: &'static str) -> TestServer {
    TestServer::start(move |request| {
        let is_identity = request.target == "/api/v2/system/identity";
        let (key, value) = if is_identity {
            ("server_id", identity)
        } else {
            ("server_name", name)
        };
        Reply::Full {
            status: 200,
            headers: Vec::new(),
            body: format!(r#"{{ "{key}": {value} }}"#).into_bytes(),
        }
    })
}

fn asked(candidate: &Candidate) -> Option<FoundServer> {
    ask(candidate, &PATIENCE, &Stop::default())
}

#[test]
fn the_first_address_with_the_announced_identity_counts() {
    let (other, ours) = (
        says(r#""other""#, r#""A""#),
        says(r#"" silo ""#, r#"" Cinema ""#),
    );
    let spare = says(r#""silo""#, r#""B""#);
    let found = asked(&candidate(&[&other, &ours, &spare])).unwrap();
    let expected = FoundServer {
        id: "silo".into(),
        name: "Cinema".into(),
        address: ours.base.clone(),
    };
    assert_eq!(found, expected);
    let targets = |server: &TestServer| -> Vec<String> {
        let requests = server.requests().into_iter();
        requests.map(|request| request.target).collect()
    };
    assert_eq!(targets(&other), ["/api/v2/system/identity"]);
    let both = ["/api/v2/system/identity", "/api/v2/theme/branding"];
    assert_eq!(targets(&ours), both);
    assert!(targets(&spare).is_empty());
    assert_eq!(asked(&candidate(&[&other])), None);
}

/// Nobody chose this server yet.
#[test]
fn it_does_not_hear_who_asks() {
    let server = says(r#""silo""#, "null");
    asked(&candidate(&[&server]));
    for request in server.requests() {
        let mut headers = request.headers.iter();
        assert!(headers.all(|(name, _)| {
            let name = name.to_lowercase();
            !name.starts_with("x-") && name != "authorization"
        }));
        let caching = request.headers.iter();
        let mut caching = caching.filter(|(name, _)| name.eq_ignore_ascii_case("cache-control"));
        assert_eq!(caching.next().unwrap().1, "no-store, no-cache");
    }
}

#[test]
fn a_server_without_a_name_has_that_of_its_announcement() {
    for given in ["null", r#"" ""#, "7"] {
        let server = says(r#""silo""#, given);
        let mut candidate = candidate(&[&server]);
        assert_eq!(asked(&candidate).unwrap().name, "Living room");
        candidate.name = " ".into();
        assert_eq!(asked(&candidate).unwrap().name, "Silo");
    }
}

#[test]
fn a_silent_address_is_left_for_the_next() {
    let silent = TestServer::start(|_| {
        std::thread::sleep(Duration::from_secs(1));
        Reply::Drop
    });
    let ours = says(r#""silo""#, r#""Cinema""#);
    let patience = Rules {
        limit: Duration::from_millis(200),
        ..PATIENCE
    };
    let found = ask(&candidate(&[&silent, &ours]), &patience, &Stop::default());
    assert_eq!(found.unwrap().address, ours.base);
    assert_eq!(PATIENCE.limit, Duration::from_secs(4));
}

#[test]
fn a_search_that_ended_asks_no_more() {
    let ours = says(r#""silo""#, r#""Cinema""#);
    let stop = Stop::default();
    stop.stop();
    assert_eq!(ask(&candidate(&[&ours]), &PATIENCE, &stop), None);
    assert!(ours.requests().is_empty());
}
