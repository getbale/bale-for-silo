use super::*;

fn server(host: &str) -> Http3Server {
    Http3Server {
        host: host.into(),
        port: 443,
        http3_port: 8443,
        until: time(seconds(SystemTime::now()) + 3600).unwrap(),
        persist: true,
        handshake: Duration::from_micros(151_250),
        tcp_speed: Some(12_500_000),
        slower_films: 1,
        rests_until: time(seconds(SystemTime::now()) + 60),
    }
}

#[test]
fn every_field_survives_the_file() {
    let plain = Http3Server {
        persist: false,
        tcp_speed: None,
        slower_films: 0,
        rests_until: None,
        ..server("two.example")
    };
    let servers = vec![server("one.example"), plain];
    assert!(decode(&encode(servers.clone())) == servers);
}

#[test]
fn a_damaged_or_foreign_file_knows_no_server() {
    let whole = encode(vec![server("one.example")]);
    for length in 0..whole.len() {
        assert!(decode(&whole[..length]).is_empty(), "{length}");
    }
    for text in ["", "null", "{}", "[1]", r#"[{"host":"one.example"}]"#] {
        assert!(decode(text.as_bytes()).is_empty(), "{text}");
    }
    // A time that no clock has drops its server only.
    let mut entries = vec![Entry::from(server("a")), Entry::from(server("b"))];
    entries[0].until = u64::MAX;
    let hosts: Vec<_> = decode(&serde_json::to_vec(&entries).unwrap())
        .into_iter()
        .map(|server| server.host)
        .collect();
    assert_eq!(hosts, ["b"]);
}

/// One test for all that goes through the app's one store and client.
#[test]
fn the_list_outlives_the_app_and_goes_with_the_sign_in() {
    let name = format!("bale-film-servers-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("film-servers.json");
    // Made once: another second has another entry.
    let one = server("one.example");
    fs::write(&path, encode(vec![one.clone()])).unwrap();

    open(path.clone());
    let client = client::existing().unwrap();
    assert!(client.http3_servers() == [one]);
    // No news, so the file isn't written again.
    fs::remove_file(&path).unwrap();
    save();
    assert!(!path.exists());

    client.restore_http3_servers(vec![server("two.example")]);
    save();
    let hosts = |path| decode(&read(path)).into_iter().map(|server| server.host);
    assert!(hosts(&path).eq(["one.example", "two.example"]));
    assert!(!path.with_extension("part").exists());

    forget();
    assert!(!path.exists() && client::existing().is_none());
    // Nor does the next film's end bring it back.
    assert!(client::shared().unwrap().http3_servers().is_empty());
    save();
    assert!(hosts(&path).next().is_none());
    fs::remove_dir_all(&folder).unwrap();
}
