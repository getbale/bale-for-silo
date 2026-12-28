//! Which commands there are, and who answers them.

/// What somebody is told who asks for something else: every command, with what it takes.
const ROUTES: &[&str] = &[
    "GET /layout",
    "POST /layout?margin=tvos|48&text=tvos|floor|default (or reset=1)",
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
    "GET /dts-probe?core=...&clips=...,...",
    "GET /audio-tap?point={pre|post}&action={arm|state|stop|take|disarm}&seconds=1..30&part={wav|log}",
    "POST /audio-tap?effect={on|off}",
    "GET /playtest?url=...&seconds=3",
    "GET /playtest-ffmpeg?url=...&seconds=3&mode=auto",
    "GET /playtest-engine?url=...&seconds=3&mode=cs|rust|rust-ffmpeg&target=bgra|fp16|rgb10 (target: rust only)",
    "GET /playtest-present?url=...&seconds=10&target=bgra|fp16|rgb10&hdr=on|off",
    "GET /rust",
    "GET /asstest[?png=ms]",
    "POST /ffmpeg?mode={policy|off}",
    "GET /ffmpeg-tune",
    "POST /ffmpeg-tune?decoder={auto|system|software|default}&tonemap={off|bt2390|hable|default} (requires decoder=auto and wrapper 2.1.0-bale.25+)&colorinfo={on|off|default} (compressed system-video colour/HDR metadata; wrapper 2.1.0-bale.26+)&readahead={on|off|default}&readsize=16384..1048576&prefetch=2..16&buffer=0..5000&ahead=0..64&delay=0..64&prio=0..2&maxres=0|1&dpb=0..16&hdr=on|off|default&white=80..400 (tone-map SDR white, nits; wins over Settings SDR Brightness)&grain=dav1d|d3d11|off|on|default&threads=0..16&swfallback=on|off&d3d12probe=on|off (each key accepts default; grain default=GPU (d3d11), on/dav1d=dav1d; swfallback=on decodes H.264/HEVC/VP9 past the hardware decoder in FFmpeg software)",
    "GET /mem?gc=1",
    "POST /mem?action=peaks-reset",
    "GET /memprobe?mode={cpu|d3d11|d3d12|mixed}&step=100&max=3400&cpu=1000",
    "GET /gc",
    "POST /gc?latency={batch|interactive|sustained|default}",
    "GET /frame-log",
    "POST /frame-log?mode={on|off}",
    "GET /start-budget",
    "POST /start-budget?seconds={1..120|default}&hang={none|open|ready}",
    "GET /seek-watchdog",
    "POST /seek-watchdog?seconds={1..120|default}&hang={none|once}",
    "GET /media-fault",
    "POST /media-fault?outage={0..600}&empty-tail={0..20}",
    "GET /language-names",
    "GET /av1-claim",
    "POST /av1-claim?height={1080|2160|2160-dav1d}",
    "GET /display-match",
    "POST /display-match?mode={on|off}",
    "GET /network-limits",
    "POST /network-limits?mode={on|off|default}",
    "GET /hdr",
    "POST /hdr?mode={pretend|off}",
    "GET /webview-test",
    "POST /webview-test?action={open-video|open-blank|close}",
    "GET /rust-home",
    "POST /rust-home?action={open|close}",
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
    "POST /goto?target=",
    "GET /targets",
    "GET /tree",
    "POST /fault/{profiles|search|catalog|home|home-empty|requests|requests-empty|request-detail|playback}",
    "POST /show/{login|login/expired|login/password|server|server/http-warning|server/discovery|servers|profiles/manage|profile/create|profile/edit|profile/picture|profile/pin|home|requests-sample}",
];

/// What the host answers so far, by path. Below `/key/` and `/press/` each name is a path of its own.
const HOSTS: &[&str] = &[
    "/artwork-loads",
    "/asstest",
    "/audio-out-test",
    "/audio-probe",
    "/audio-tap",
    "/audio-track",
    "/av1-claim",
    "/av1-decoder",
    "/buffering",
    "/caps",
    "/captions",
    "/delivery",
    "/display-match",
    "/dts-probe",
    "/engine-events",
    "/engine-target",
    "/fault/app",
    "/fault/catalog",
    "/fault/change-account",
    "/fault/home",
    "/fault/home-empty",
    "/fault/playback",
    "/fault/profiles",
    "/fault/request-detail",
    "/fault/requests",
    "/fault/requests-empty",
    "/fault/search",
    "/ffmpeg",
    "/ffmpeg-tune",
    "/focus",
    "/frame-log",
    "/frame-trace",
    "/gc",
    "/goto",
    "/gpu-timing",
    "/hdr",
    "/home",
    "/language-names",
    "/layout",
    "/media-fault",
    "/mem",
    "/mem-pressure",
    "/memprobe",
    "/network-limits",
    "/open",
    "/output-depth",
    "/overlays",
    "/packet-source",
    "/play",
    "/play-url",
    "/playback",
    "/playtest",
    "/playtest-engine",
    "/playtest-ffmpeg",
    "/playtest-present",
    "/rav1g-tune",
    "/reentry",
    "/rust",
    "/rust-calendar",
    "/rust-detail",
    "/rust-dialogs",
    "/rust-grid",
    "/rust-home",
    "/rust-home-sections",
    "/rust-landing",
    "/rust-pages",
    "/rust-player",
    "/rust-profile-editor",
    "/rust-profiles",
    "/rust-requests",
    "/rust-search",
    "/rust-settings",
    "/rust-shell",
    "/rust-signin",
    "/rust-ui-trueline",
    "/seek",
    "/seek-watchdog",
    "/show/accounts",
    "/show/home",
    "/show/login",
    "/show/login/expired",
    "/show/login/password",
    "/show/profile/create",
    "/show/profile/edit",
    "/show/profile/picture",
    "/show/profile/pin",
    "/show/profiles/manage",
    "/show/requests-sample",
    "/show/server",
    "/show/server/discovery",
    "/show/server/http-warning",
    "/show/servers",
    "/speed",
    "/start-budget",
    "/stats",
    "/stats-rows",
    "/storage",
    "/suboverlay",
    "/subtest",
    "/targets",
    "/threads",
    "/toast",
    "/tonemap-bench",
    "/tonemap-churn",
    "/tonemap-debug",
    "/tonemap-size",
    "/tree",
    "/type",
    "/ui-delay",
    "/wait",
    "/webview-test",
    "/where",
    "/key/",
    "/press/",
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
    "/gc",
    "/gpu-timing",
    "/home",
    "/layout",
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
    "/playtest-ffmpeg",
    "/rav1g-tune",
    "/rust-calendar",
    "/rust-detail",
    "/rust-dialogs",
    "/rust-home",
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
    "/webview-test",
];

/// The answer to what nobody knows.
pub fn unknown() -> String {
    format!("routes: {}\n", ROUTES.join(", "))
}

/// The answer to a command of the host's in a program that has none.
pub fn without_host(path: &str) -> String {
    format!("this build doesn't have {path}\n")
}

/// Whether it is the host that answers.
pub fn is_hosts(path: &str) -> bool {
    HOSTS.iter().any(|known| match known.strip_suffix('/') {
        Some(_) => path.starts_with(known),
        None => path == *known,
    })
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
        assert!(text.starts_with("routes: GET /layout, "));
        assert!(text.ends_with("}\n"));
        assert_eq!(text.lines().count(), 1);
    }

    #[test]
    fn a_path_with_a_name_below_it_is_known_whatever_the_name() {
        assert!(is_hosts("/caps") && is_hosts("/key/enter") && is_hosts("/press/a"));
        assert!(!is_hosts("/key") && !is_hosts("/caps/x") && !is_hosts("/nothing"));
    }

    #[test]
    fn a_query_that_names_a_key_twice_is_refused_where_it_was() {
        for path in ["/open", "/navlog", "/frame-log", "/webview-test"] {
            assert!(takes_keys_once(path), "{path}");
        }
        assert!(!takes_keys_once("/log") && !takes_keys_once("/type"));
    }
}
