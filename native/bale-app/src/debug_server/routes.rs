//! Which commands there are.

/// What somebody is told who asks for something else: every command, with what it takes.
const ROUTES: &[&str] = &[
    "GET /gpu-timing",
    "POST /gpu-timing?mode={on|off}",
    "GET /log?since=N",
    "POST /press/{up|down|left|right|a|b|menu|view|lb|rb|lt|rt}",
    "POST /key/{VirtualKey}",
    "POST /type?text=",
    "GET /focus",
    "GET /where",
    "POST /home",
    "POST /open?id=...&file=...",
    "POST /play?id=...&file=...&start=...",
    "POST /play-url?url=...&start=...&sub=N",
    "GET /navlog?n=50",
    "GET /stats",
    "GET /frame-trace",
    "POST /frame-trace?action=reset",
    "GET /stats-rows",
    "POST /stats-rows?action={hide|show|only|reset}&labels=...",
    "GET /caps",
    "GET /audio-probe",
    "GET /audio-out-test?seconds=5&tone=440",
    "GET /audio-out-test?variants=1",
    "GET /audio-tap?point={pre|post}&action={arm|state|stop|take|disarm}&seconds=1..30&part={wav|log}",
    "POST /audio-tap?effect={on|off}",
    "GET /ffmpeg-tune",
    "POST /ffmpeg-tune?decoder={auto|system|software|default}&tonemap={off|bt2390|hable|default} (requires decoder=auto and wrapper 2.1.0-bale.25+)&colorinfo={on|off|default} (compressed system-video colour/HDR metadata; wrapper 2.1.0-bale.26+)&readahead={on|off|default}&readsize=16384..1048576&prefetch=2..16&buffer=0..5000&ahead=0..64&delay=0..64&prio=0..2&maxres=0|1&dpb=0..16&hdr=on|off|default&white=80..400 (tone-map SDR white, nits; wins over Settings SDR Brightness)&grain=dav1d|d3d11|off|on|default&threads=0..16&swfallback=on|off&d3d12probe=on|off (each key accepts default; grain default=GPU (d3d11), on/dav1d=dav1d; swfallback=on decodes H.264/HEVC/VP9 past the hardware decoder in FFmpeg software)",
    "GET /mem",
    "POST /mem?action=peaks-reset",
    "GET /memprobe?mode={cpu|d3d11|d3d12|mixed}&step=100&max=3400&cpu=1000",
    "GET /frame-log",
    "POST /frame-log?mode={on|off}",
    "GET /start-budget",
    "POST /start-budget?seconds={1..120|default}&hang={none|open|ready}",
    "GET /seek-watchdog",
    "POST /seek-watchdog?seconds={1..120|default}&hang={none|once}",
    "GET /media-fault",
    "POST /media-fault?server={0..600}&outage={0..600}&hang={0..600}&empty-tail={0..20}",
    "GET /av1-claim",
    "POST /av1-claim?height={1080|2160|2160-dav1d}",
    "GET /display-match",
    "POST /display-match?mode={on|off}",
    "GET /network-limits",
    "POST /network-limits?mode={on|off|default}",
    "GET /hdr",
    "POST /hdr?mode={pretend|off}",
    "GET /rust-grid",
    "GET /rust-landing",
    "GET /rust-detail",
    "GET /rust-search",
    "GET /rust-settings",
    "GET /rust-ui-trueline",
    "POST /seek?seconds=...&pause=true",
    "GET /buffering",
    "POST /buffering?action=stall&ms=8000",
    "POST /playback?state={play|pause|toggle}",
    "GET /captions",
    "POST /captions?action={cc|cc1|cc2|cc3|cc4|off}",
    "GET /audio-track[?ordinal=N]",
    "GET /engine-events[?on=1|0]",
    "GET /wait?for={page ...|loaded|text ...|focus ...}&timeout=8000",
    "GET /targets",
    "POST /fault/{profiles|search|catalog|home|home-empty|requests|requests-empty|request-detail|playback}",
    "POST /show/{login|login/expired|login/password|server|server/http-warning|server/discovery|servers|profiles/manage|profile/create|profile/edit|profile/picture|profile/pin|home|requests-sample|search-request/some|search-request/none|search-request/people|search-request/filter}",
];

/// Where a query that names a key twice is a slip that must not do anything.
const ONCE: &[&str] = &[
    "/audio-out-test",
    "/audio-tap",
    "/audio-track",
    "/av1-claim",
    "/av1-decoder",
    "/captions",
    "/delivery",
    "/display-match",
    "/engine-events",
    "/engine-target",
    "/ffmpeg-tune",
    "/frame-log",
    "/frame-trace",
    "/gpu-timing",
    "/home",
    "/media-fault",
    "/mem-pressure",
    "/memprobe",
    "/navlog",
    "/network-limits",
    "/open",
    "/output-depth",
    "/packet-source",
    "/play",
    "/play-url",
    "/rav1g-tune",
    "/rust-calendar",
    "/rust-detail",
    "/rust-dialogs",
    "/rust-home-sections",
    "/rust-landing",
    "/rust-pages",
    "/rust-player",
    "/rust-profile-editor",
    "/rust-profiles",
    "/rust-requests",
    "/rust-settings",
    "/rust-shell",
    "/rust-signin",
    "/rust-ui-trueline",
    "/seek-watchdog",
    "/start-budget",
    "/stats-rows",
];

/// The answer to what nobody knows.
pub fn unknown() -> String {
    format!("routes: {}\n", ROUTES.join(", "))
}

/// Whether a query's keys may come once only.
pub fn takes_keys_once(path: &str) -> bool {
    ONCE.contains(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_asks_for_something_else_is_told_every_command() {
        let text = unknown();
        assert!(text.starts_with("routes: GET /gpu-timing, "));
        assert!(text.ends_with("}\n"));
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn a_query_that_names_a_key_twice_is_refused_where_it_was() {
        for path in ["/open", "/navlog", "/frame-log"] {
            assert!(takes_keys_once(path), "{path}");
        }
        assert!(!takes_keys_once("/log") && !takes_keys_once("/type"));
    }
}
