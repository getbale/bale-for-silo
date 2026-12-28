//! The shape of a plan's HLS playlist. Playlists have signed addresses of segments and keys: only counts are said.

use bale_core::api::ApiError;
use bale_core::hls::resolve_child;

use crate::failure::{Done, Failure};

/// The media playlist at `address`, or the first one that a playlist of variants there names, in one line.
pub fn describe(address: &str, server: &str, fetch: impl Fn(&str) -> Done<String>) -> Done<String> {
    let text = fetch(address)?;
    let lines = lines(&text);
    if !has(&lines, "#EXT-X-STREAM-INF:") {
        return Ok(shape(&lines));
    }
    let first = lines.iter().find(|line| !line.starts_with('#'));
    let first = first.and_then(|line| resolve_child(address, line, server));
    let first = first.ok_or(ApiError::Invalid(
        "The HLS playlist names an address outside the server's media routes.",
    ));
    let text = fetch(&first?)?;
    let lines = self::lines(&text);
    match has(&lines, "#EXT-X-STREAM-INF:") {
        true => Err(Failure::said("There is no HLS media playlist.")),
        false => Ok(shape(&lines)),
    }
}

fn lines(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    lines.filter(|line| !line.is_empty()).collect()
}

fn has(lines: &[&str], tag: &str) -> bool {
    lines.iter().any(|line| line.starts_with(tag))
}

fn shape(lines: &[&str]) -> String {
    let kind = if lines.contains(&"#EXT-X-PLAYLIST-TYPE:EVENT") {
        "EVENT"
    } else if lines.contains(&"#EXT-X-PLAYLIST-TYPE:VOD") {
        "VOD"
    } else {
        "unspecified"
    };
    let durations = lines
        .iter()
        .filter_map(|line| line.strip_prefix("#EXTINF:"));
    let durations: Vec<f64> = durations.map(seconds).collect();
    let (count, sum) = (durations.len(), durations.iter().sum::<f64>());
    format!(
        "hls type={kind} endlist={} start_tag={} init_map={} segments={count} produced_seconds={}",
        lines.contains(&"#EXT-X-ENDLIST"),
        has(lines, "#EXT-X-START:"),
        has(lines, "#EXT-X-MAP:"),
        super::brief(sum)
    )
}

/// Of "6.006,". What isn't a length counts as none.
fn seconds(value: &str) -> f64 {
    let seconds = value.split(',').next().unwrap_or_default().trim().parse();
    let seconds = seconds
        .ok()
        .filter(|seconds: &f64| seconds.is_finite() && *seconds > 0.0);
    seconds.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://silo.example";
    const MEDIA: &str = "https://silo.example/api/v2/playback/transcode/1/v.m3u8?st=grant";

    #[test]
    fn a_playlist_is_counts_only() {
        let playlist = "#EXTM3U\r\n#EXT-X-PLAYLIST-TYPE:EVENT\r\n#EXT-X-START:TIME-OFFSET=0\r\n\
             #EXT-X-MAP:URI=\"init.mp4?st=grant\"\r\n#EXTINF:6.006,\r\na.m4s?st=grant\r\n#EXTINF:3.5,x\r\nb.m4s\r\n\
             #EXTINF:nan,\r\nc.m4s\r\n#EXT-X-ENDLIST\r\n";
        let line = describe(MEDIA, SERVER, |_| Ok(playlist.to_owned())).unwrap();
        let expected = "hls type=EVENT endlist=true start_tag=true init_map=true segments=3 produced_seconds=9.506";
        assert_eq!(line, expected);
    }

    #[test]
    fn the_first_variant_is_read_on_the_server_only() {
        let variants = |child: &str| format!("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n{child}\n");
        let read = |child: &str| {
            describe(MEDIA, SERVER, |address| {
                Ok(match address == MEDIA {
                    true => variants(child),
                    false => {
                        format!("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#{address}\n#EXTINF:2,\na\n")
                    }
                })
            })
        };
        let line = read("low/v.m3u8?st=grant").unwrap();
        assert!(
            line.contains("type=VOD") && line.contains("segments=1"),
            "{line}"
        );
        assert!(!line.contains("grant"), "{line}");
        assert!(read("https://elsewhere.example/v.m3u8").is_err());
        assert!(read("/api/v2/auth/device/start").is_err());
    }
}
