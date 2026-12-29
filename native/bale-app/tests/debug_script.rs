//! scripts/bale-debug.sh: which request each command sends, which arguments it refuses before it asks anything, and what it
//! keeps in its log. A small program named `curl` takes the requests, so no console is asked. What Bale answers is tested
//! beside src/debug_server.
#![cfg(target_os = "linux")]

mod debug_script {
    mod film_switches;
    mod log;
    mod player;
    mod probes;
    mod run;
    mod screen;
}
