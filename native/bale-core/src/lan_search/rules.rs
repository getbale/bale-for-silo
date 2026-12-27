//! What an announcement says, which of its addresses may be asked, and in which order servers are listed.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};

use super::FoundServer;
use crate::dotnet::ordinal_ignore_case_cmp;

const MOST_ADDRESSES: usize = 4;

/// How often a listed server may miss in a row.
const MOST_MISSES: u32 = 3;

/// The identity in the announcement's text. Without one it can't be told whether the server is what it says.
pub fn server_id(text: &[String]) -> Option<String> {
    let mut ids = text.iter().filter_map(|entry| {
        let (name, value) = entry.split_once('=')?;
        name.eq_ignore_ascii_case("id").then(|| value.trim())
    });
    ids.find(|id| !id.is_empty()).map(str::to_owned)
}

/// The addresses to ask, IPv4 first. Only plain numbers of another device: a name could lead anywhere.
pub fn origins(addresses: &[String], port: u16) -> Vec<String> {
    if port == 0 {
        return Vec::new();
    }
    let literal = |address: &String| {
        let address = address.trim().trim_start_matches('/');
        // What follows the percent sign is this device's network adapter.
        address.split('%').next().unwrap_or_default().to_owned()
    };
    // As an address is saved, which leaves the usual port out.
    let port = match port {
        80 => String::new(),
        port => format!(":{port}"),
    };
    let (mut v4, mut v6) = (Vec::new(), Vec::new());
    for address in addresses.iter().map(literal) {
        if let Ok(address) = address.parse::<Ipv4Addr>() {
            if is_usable_v4(address) {
                v4.push(format!("http://{address}{port}"));
            }
        } else if let Ok(address) = address.parse::<Ipv6Addr>()
            && is_usable_v6(address)
        {
            v6.push(format!("http://[{address}]{port}"));
        }
    }
    let mut seen = HashSet::new();
    let all = v4.into_iter().chain(v6);
    let all = all.filter(|origin| seen.insert(origin.clone()));
    all.take(MOST_ADDRESSES).collect()
}

fn is_usable_v4(address: Ipv4Addr) -> bool {
    let first = address.octets()[0];
    first != 0 && first != 127 && first < 224
}

fn is_usable_v6(address: Ipv6Addr) -> bool {
    let is_v4 = address.to_ipv4_mapped().is_some();
    let is_here = address.is_loopback() || address.is_unspecified();
    !(is_v4 || is_here || address.is_multicast() || address.is_unicast_link_local())
}

/// Whether a server is listed, and how often in a row it has missed since it last answered.
#[derive(Clone, Debug, Default)]
pub struct Health {
    pub row: Option<FoundServer>,
    pub misses: u32,
}

impl Health {
    pub fn confirm(&mut self, answer: Option<FoundServer>) {
        if answer.is_some() {
            self.row = answer;
            self.misses = 0;
        } else if self.row.is_some() {
            self.misses += 1;
            if self.misses >= MOST_MISSES {
                self.row = None;
            }
        }
    }
}

/// The list: each server once, at the address that is best to reach, in the order of their names.
pub fn rows<'a>(all: impl Iterator<Item = &'a Health>) -> Vec<FoundServer> {
    let listed = all.filter_map(|health| Some((health.row.as_ref()?, health.misses)));
    let mut listed: Vec<_> = listed.collect();
    let by_address = |a: &FoundServer, b: &FoundServer| a.address.cmp(&b.address);
    listed.sort_by(|(a, a_misses), (b, b_misses)| {
        a_misses.cmp(b_misses).then_with(|| by_address(a, b))
    });
    let mut seen = HashSet::new();
    let rows = listed.into_iter().map(|(row, _)| row);
    let mut rows: Vec<_> = rows.filter(|row| seen.insert(&row.id)).cloned().collect();
    rows.sort_by(|a, b| -> Ordering {
        ordinal_ignore_case_cmp(Some(&a.name), Some(&b.name)).then_with(|| by_address(a, b))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(all: &[&str]) -> Vec<String> {
        all.iter().map(|&text| text.to_owned()).collect()
    }

    #[test]
    fn an_announcement_needs_an_identity() {
        let id = |text: &[&str]| server_id(&texts(text));
        let found = id(&["v=2", "ID= deployment ", "other=value"]);
        assert_eq!(found.as_deref(), Some("deployment"));
        // The rest of it may hold the sign again, and an empty one doesn't count.
        let found = id(&["id", "id= ", "id=a=b", "id=c"]);
        assert_eq!(found.as_deref(), Some("a=b"));
        assert_eq!(id(&["name=Silo", "id= "]), None);
        assert_eq!(id(&["version=2"]), None);
        assert_eq!(id(&[]), None);
    }

    #[test]
    fn only_a_few_plain_addresses_of_another_device_are_asked() {
        let addresses = texts(&[
            "2001:db8::1",
            "192.0.2.10",
            "192.0.2.10",
            "127.0.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1%3",
            "ff02::1",
            "silo.local",
            "2130706433",
            "192.0.2",
            "",
            "::ffff:127.0.0.1",
            "/192.0.2.11 ",
            "192.0.2.12",
            "192.0.2.13",
        ]);
        let expected = [10, 11, 12, 13].map(|last| format!("http://192.0.2.{last}:8090"));
        assert_eq!(origins(&addresses, 8090), expected);
        let v6 = texts(&["2001:db8::1", "2001:DB8:0::1%7", "192.0.2.10"]);
        let expected = ["http://192.0.2.10:8090", "http://[2001:db8::1]:8090"];
        assert_eq!(origins(&v6, 8090), expected);
        assert_eq!(origins(&v6[2..], 80), ["http://192.0.2.10"]);
        assert!(origins(&v6, 0).is_empty());
    }

    fn server(id: &str, name: &str, last: u8) -> FoundServer {
        FoundServer {
            id: id.into(),
            name: name.into(),
            address: format!("http://192.0.2.{last}:8090"),
        }
    }

    #[test]
    fn each_server_is_listed_once_in_the_order_of_names() {
        let health = |row, misses| Health {
            row: Some(row),
            misses,
        };
        let all = [
            health(server("same", "Beta", 10), 2),
            health(server("same", "Beta", 12), 0),
            health(server("same", "Beta", 11), 0),
            Health::default(),
            health(server("other", "alpha", 14), 0),
            health(server("third", "ALPHA", 13), 1),
        ];
        // The one that answered last time, then the lowest address.
        let expected = [
            server("third", "ALPHA", 13),
            server("other", "alpha", 14),
            server("same", "Beta", 11),
        ];
        assert_eq!(rows(all.iter()), expected);
    }

    #[test]
    fn a_listed_server_may_miss_twice() {
        let row = || Some(server("deployment", "Example", 10));
        let mut health = Health::default();
        health.confirm(None);
        assert_eq!((health.row.clone(), health.misses), (None, 0));
        health.confirm(row());
        health.confirm(None);
        health.confirm(None);
        assert_eq!((health.row.clone(), health.misses), (row(), 2));
        health.confirm(row());
        assert_eq!(health.misses, 0);
        for _ in 0..3 {
            health.confirm(None);
        }
        assert_eq!(health.row, None);
    }
}
