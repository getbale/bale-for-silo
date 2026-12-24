using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The Options panel's Info tab (TvPlayerHud.kt HudInfoPane): what is playing in names people know, read from the
/// effective recipe when the server converts, else the source (native/bale-core/src/playback_stats/options_facts.rs).
/// </summary>
public static class PlaybackOptionsInfo
{
    /// <summary>
    /// The Options shelf's Info facts line (ui-components.md §B.3 item 5): length · resolution · route · codecs · audio ·
    /// subtitles, each left out when unknown; subtitles as "English subtitles", none when off.
    /// </summary>
    /// <param name="playingAudio">
    /// The catalog track that plays (the plan's selected audio index in the file's audio_tracks). A plan for a
    /// non-default track can leave its source audio fields out, so the track fills them in.
    /// </param>
    public static string Facts(PlaybackPlan plan, double? durationSeconds, string? subtitles, PlayedAudioTrack? playingAudio = null)
    {
        var clock = durationSeconds is > 0 and { } duration && double.IsFinite(duration)
            ? PlaybackTransportFeedback.Clock(duration, forceHours: duration >= 3600) : null;
        return BaleCorePlaybackStats.OptionsFacts(plan, clock, subtitles, playingAudio);
    }

    /// <summary>TvPlayerHud.kt videoCodecShortName: "H.264" rather than "avc1.640029".</summary>
    public static string? VideoCodecName(string? codec) => BaleCorePlaybackStats.Label("video_codec_name", codec);

    public static string? AudioCodecName(string? codec) => BaleCorePlaybackStats.Label("audio_codec_name", codec);
}
