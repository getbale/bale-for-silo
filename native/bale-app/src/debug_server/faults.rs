//! Requests that fail although the server is there: `fault` for the next one that a page makes, and `media-fault` for a film's,
//! or for all of them.

use bale_core::media_fault::{self, SetArgs};

use super::Around;
use super::answer::Answer;
use super::request::{Query, Request, whole};

const MEDIA_USAGE: &str = "usage: GET /media-fault or POST /media-fault?server={0..600}&outage={0..600}&hang={0..600}&empty-tail={0..20}\n";
const LONGEST_OUTAGE_SECONDS: u32 = 600;
const LONGEST_EMPTY_TAIL: u32 = 20;

/// The next call of one name (`Call::name`) gets no answer, or an empty one.
struct Fault {
    /// After `/fault/`.
    path: &'static str,
    call: &'static str,
    is_empty: bool,
    says: &'static str,
}

const FAULTS: &[Fault] = &[
    Fault {
        path: "profiles",
        call: "profiles",
        is_empty: false,
        says: "next picker profile-list load will fail once; Retry will load normally\n",
    },
    Fault {
        path: "search",
        call: "search titles",
        is_empty: false,
        says: "the next search for titles will fail once; Retry searches normally\n",
    },
    Fault {
        path: "catalog",
        call: "a page of cards",
        is_empty: false,
        says: "the next page a grid reads will fail once; Retry reads it from the server\n",
    },
    Fault {
        path: "home",
        call: "Home's rows",
        is_empty: false,
        says: "next Home load will fail once; existing rows survive quiet refresh failures; Retry will load normally\n",
    },
    Fault {
        path: "home-empty",
        call: "Home's rows",
        is_empty: true,
        says: "next Home load will return no rows once; Refresh will load normally\n",
    },
    Fault {
        path: "requests",
        call: "the requests",
        is_empty: false,
        says: "next Requests load will fail once; existing shelves survive; Retry will read normally\n",
    },
    Fault {
        path: "requests-empty",
        call: "the requests",
        is_empty: true,
        says: "next Requests load will return no rows once; re-enter Requests to read normally\n",
    },
    Fault {
        path: "request-detail",
        call: "a requested title",
        is_empty: false,
        says: "next request-detail load will fail once; Retry will read normally\n",
    },
];

/// None: there is no such fault.
pub fn next_call(name: &str, query: &Query, around: &impl Around) -> Option<Answer> {
    if name == "app" {
        return Some(any_call(query, around));
    }
    let fault = FAULTS.iter().find(|fault| fault.path == name)?;
    around.fail_next_call(fault.call, fault.is_empty);
    Some(Answer::ok(fault.says))
}

fn any_call(query: &Query, around: &impl Around) -> Answer {
    let Some(call) = query.get("call").filter(|call| !call.is_empty()) else {
        return Answer::bad("call=<name>: as the log calls it, such as \"a person\"\n");
    };
    around.fail_next_call(call, false);
    Answer::ok(format!(
        "the next \"{call}\" that a page reads itself will fail once\n"
    ))
}

/// What is armed and what the films recovered from; a POST arms.
pub fn media(request: &Request, around: &impl Around) -> Answer {
    if request.method == "GET" {
        if !request.query.is_empty() {
            return Answer::bad(MEDIA_USAGE);
        }
        return Answer::ok(media_fault::state().lines());
    }
    let Some(faults) = armed_by(&request.query) else {
        return Answer::bad(MEDIA_USAGE);
    };
    let state = media_fault::set(faults).lines();
    let line = state.trim_end().replace('\n', " ");
    around.log(&format!("Debug media fault: {line}"));
    Answer::ok(state)
}

/// All of it is right, or nothing is armed. None: it isn't.
fn armed_by(query: &Query) -> Option<SetArgs> {
    if query.is_empty() || !query.has_only(&["server", "outage", "hang", "empty-tail"]) {
        return None;
    }
    let number = |key: &str, most: u32| match query.get(key) {
        None => Some(None),
        Some(text) => whole(text).filter(|number| *number <= most).map(Some),
    };
    Some(SetArgs {
        server_seconds: number("server", LONGEST_OUTAGE_SECONDS)?.map(u64::from),
        outage_seconds: number("outage", LONGEST_OUTAGE_SECONDS)?.map(u64::from),
        hang_seconds: number("hang", LONGEST_OUTAGE_SECONDS)?.map(u64::from),
        empty_tail: number("empty-tail", LONGEST_EMPTY_TAIL)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outage, hang and empty tail. Nothing is ever armed here: it would reach the other tests' films.
    fn armed(pairs: &[(&str, &str)]) -> Option<(Option<u64>, Option<u64>, Option<u32>)> {
        let args = armed_by(&Query::of(pairs))?;
        Some((args.outage_seconds, args.hang_seconds, args.empty_tail))
    }

    #[test]
    fn an_outage_and_a_hang_take_up_to_ten_minutes() {
        for (text, seconds) in [("0", 0), ("40", 40), ("600", 600)] {
            assert_eq!(
                armed(&[("outage", text)]),
                Some((Some(seconds), None, None))
            );
            assert_eq!(armed(&[("hang", text)]), Some((None, Some(seconds), None)));
        }
    }

    #[test]
    fn the_server_goes_for_up_to_ten_minutes() {
        let seconds =
            |text| armed_by(&Query::of(&[("server", text)])).map(|args| args.server_seconds);
        assert_eq!(seconds("0"), Some(Some(0)));
        assert_eq!(seconds("600"), Some(Some(600)));
        assert_eq!(seconds("601"), None);
    }

    #[test]
    fn an_empty_tail_comes_alone_or_with_an_outage() {
        assert_eq!(armed(&[("empty-tail", "3")]), Some((None, None, Some(3))));
        let both = armed(&[("outage", "0"), ("empty-tail", "20")]);
        assert_eq!(both, Some((Some(0), None, Some(20))));
    }

    #[test]
    fn anything_else_is_refused_whatever_comes_with_it() {
        assert_eq!(armed(&[]), None);
        for (key, value) in [
            ("outage", ""),
            ("outage", "-1"),
            ("outage", "601"),
            ("outage", "1.5"),
            ("outage", " 4"),
            ("outage", "+4"),
            ("outage", "4s"),
            ("hang", "601"),
            ("hang", ""),
            ("empty-tail", "21"),
            ("empty-tail", "-1"),
            ("empty-tail", "two"),
            ("seconds", "4"),
        ] {
            assert_eq!(armed(&[(key, value)]), None, "{key}={value}");
            assert_eq!(
                armed(&[("outage", "40"), (key, value)]),
                None,
                "{key}={value}"
            );
        }
    }
}
