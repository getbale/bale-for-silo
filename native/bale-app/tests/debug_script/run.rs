//! Runs the script beside a `curl` that only writes down what it is asked for.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process};

const CURL: &str = r#"#!/usr/bin/env bash
printf '%s\0' "$@" END >> "$FAKE_CURL/asked"
destination=/dev/stdout
while (( $# > 0 )); do
  case "$1" in
    --output) destination="$2"; shift ;;
    --write-out) status=1; shift ;;
  esac
  shift
done
cat "$FAKE_CURL/answer" > "$destination"
[[ -z "${status:-}" ]] || printf '%s' "$FAKE_CURL_STATUS"
exit "$FAKE_CURL_EXIT"
"#;

/// What Bale would answer, and how curl would end.
pub struct Answer {
    pub text: &'static str,
    pub status: &'static str,
    pub exit: i32,
}

pub const FINE: Answer = Answer {
    text: "done\n",
    status: "200",
    exit: 0,
};

pub struct Ran {
    pub exit: i32,
    pub output: String,
    pub error: String,
    /// "POST /seek 45s seconds=12 pause=false", one for each request.
    pub asked: Vec<String>,
    pub log: String,
}

/// A folder of this run alone, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bale-debug-script-{}-{number}", process::id());
        let folder = env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Folder(folder)
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.0);
    }
}

pub fn script_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts")
        .join(name)
}

/// `arguments` go to the script as they are.
pub fn run(arguments: &[&str], answer: &Answer) -> Ran {
    let folder = Folder::new();
    let curl = folder.0.join("curl");
    fs::write(&curl, CURL).unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(folder.0.join("answer"), answer.text).unwrap();
    let path = env::join_paths(
        [folder.0.clone()]
            .into_iter()
            .chain(env::split_paths(&env::var_os("PATH").unwrap())),
    );

    let ended = Command::new("bash")
        .arg(script_file("bale-debug.sh"))
        .args(arguments)
        .current_dir(&folder.0)
        .env("PATH", path.unwrap())
        .env("FAKE_CURL", &folder.0)
        .env("FAKE_CURL_STATUS", answer.status)
        .env("FAKE_CURL_EXIT", answer.exit.to_string())
        .env("XBOX_HOST", "debug.invalid")
        .env("XDG_RUNTIME_DIR", &folder.0)
        .env("XDG_STATE_HOME", &folder.0)
        // Nobody holds this console: the real one may be another's while tests run.
        .env("XBOX_LOCK_DIR", folder.0.join("xbox-lock"))
        .env_remove("XBOX_LOCK_HOLDER")
        .env_remove("XBOX_USER")
        .env_remove("BALE_DEBUG_COMMAND_LOG")
        .output()
        .unwrap();
    Ran {
        exit: ended.status.code().unwrap(),
        output: String::from_utf8(ended.stdout).unwrap(),
        error: String::from_utf8(ended.stderr).unwrap(),
        asked: requests(&folder.read("asked")),
        log: folder.read("bale-debug/commands.log"),
    }
}

fn requests(asked: &str) -> Vec<String> {
    let calls = asked.split("END\0").filter(|call| !call.is_empty());
    calls.map(request).collect()
}

/// Panics at an option that no command has needed so far.
fn request(call: &str) -> String {
    let (mut method, mut seconds, mut address) = ("GET", String::new(), "");
    let (mut data, mut is_query) = (Vec::new(), false);
    let mut words = call.split_terminator('\0');
    while let Some(word) = words.next() {
        let mut value = || words.next().unwrap();
        match word {
            "-X" => method = value(),
            "-G" => is_query = true,
            "--max-time" => seconds = format!(" {}s", value()),
            "--data-urlencode" => data.push(value()),
            "--connect-timeout" => assert_eq!(value(), "3"),
            "--output" | "--write-out" => _ = value(),
            // A refusal's text is shown too.
            "--fail-with-body" | "-sS" | "-fsSk" => {}
            _ => {
                assert!(address.is_empty() && !word.starts_with('-'), "{word}");
                address = word;
            }
        }
    }
    assert!(is_query || data.is_empty(), "{call}");
    let asked = match address.strip_prefix("https://debug.invalid:11443") {
        Some(asked) => format!("portal{asked}"),
        None => address.replacen("http://debug.invalid:8790", "", 1),
    };
    let sent: String = data.iter().map(|each| format!(" {each}")).collect();
    format!("{method} {asked}{seconds}{sent}")
}

/// Words apart by a space; `''` is an empty one.
fn words(command: &str) -> Vec<&str> {
    let words = command.split(' ');
    words
        .map(|word| if word == "''" { "" } else { word })
        .collect()
}

/// Each command and the one request it sends.
pub fn assert_asks(commands: &[(&str, &str)]) {
    for (command, asked) in commands {
        let ran = run(&words(command), &FINE);
        assert_eq!(ran.asked, [*asked], "{command}: {}", ran.error);
        assert_eq!((ran.exit, &*ran.output), (0, "done\n"), "{command}");
    }
}

/// Each command says how it is used instead, and asks nothing.
pub fn assert_refuses(commands: &[&str]) {
    for command in commands {
        assert_refuses_words(&words(command));
    }
}

pub fn assert_refuses_words(arguments: &[&str]) {
    let ran = run(arguments, &FINE);
    assert_eq!(ran.asked, [""; 0], "{arguments:?}");
    assert_eq!((ran.exit, &*ran.output), (2, ""), "{arguments:?}");
    let usage = ran.error.strip_prefix("usage: scripts/bale-debug.sh ");
    let shows_usage = usage.is_some_and(|usage| usage.contains(arguments[0]));
    assert!(shows_usage, "{arguments:?}: {}", ran.error);
    assert!(ran.log.contains("\tHTTP=none exit=2\t"), "{}", ran.log);
}
