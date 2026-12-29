//! `bale-debug.sh media-fault server=`: alone in a program, as the switch reaches every request of the whole program.
#![cfg(feature = "debug-probes")]

use std::io::{Read, Write};
use std::net::TcpListener;

use bale_core::http::{Pool, with_agent};
use bale_core::media_fault::{SetArgs, outage, set};

#[test]
fn without_its_server_no_request_is_answered_until_it_is_back() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut line in server.incoming().map_while(Result::ok) {
            let _ = line.read(&mut [0; 4096]);
            let _ = line.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        }
    });
    let is_answered = |pool| with_agent(pool, &url, |agent| agent.get(&url).call()).is_ok();
    let server_goes_for = |seconds| {
        set(SetArgs {
            server_seconds: Some(seconds),
            ..Default::default()
        })
    };

    assert!(is_answered(Pool::Menus));
    assert!((29_000..=30_000).contains(&server_goes_for(30).server_remaining_ms));
    assert!(outage(), "films lose the server too");
    assert!(!is_answered(Pool::Menus) && !is_answered(Pool::Film));

    assert_eq!(server_goes_for(0).server_remaining_ms, 0);
    assert!(!outage() && is_answered(Pool::Menus) && is_answered(Pool::Film));
}
