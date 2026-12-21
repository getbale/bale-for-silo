// The C# originals, before the Rust port (docs/rust-port.md slice 25), for differential tests only.
using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference.Stats;

/// <summary>
/// The Options panel's Info tab (TvPlayerHud.kt HudInfoPane): what is playing in names people know, read from the
/// effective recipe when the server converts, else the source.
/// </summary>
internal static class PlaybackOptionsInfo
{
    /// <summary>
    /// The Options shelf's Info facts line (ui-components.md §B.3 item 5): length · resolution · route · codecs · audio ·
    /// subtitles, each left out when unknown; subtitles as "English subtitles", none when off.
    /// </summary>
    /// <param name="playingAudio">
    /// The catalog track that plays (the plan's selected audio index in the file's audio_tracks). A plan for a
    /// non-default track can leave its source audio fields out, so the track fills them in.
    /// </param>
    public static string Facts(PlaybackPlan plan, double? durationSeconds, string? subtitles, AudioTrack? playingAudio = null)
    {
        var parts = new List<string?>
        {
            durationSeconds is > 0 and { } duration && double.IsFinite(duration)
                ? PlaybackTransportFeedback.Clock(duration, forceHours: duration >= 3600) : null,
            ResolutionName(plan.EffectiveRecipe?.Height ?? plan.Source?.Height),
            PlaybackStats.FromPlan(plan).Decision,
            VideoCodecName(plan.EffectiveRecipe?.VideoCodec ?? plan.Source?.VideoCodec),
            AudioValue(plan, playingAudio),
            string.IsNullOrWhiteSpace(subtitles) || subtitles.Trim() == "Off" ? null : subtitles.Trim() + " subtitles",
        };
        return string.Join(" · ", parts.Where(part => !string.IsNullOrWhiteSpace(part)));
    }

    /// <summary>
    /// What the audio is: "Dolby Digital · 5.1"; when the server converts it, "Dolby TrueHD · 7.1 → AAC · Stereo",
    /// so a remux that re-encodes only the audio still shows.
    /// </summary>
    private static string? AudioValue(PlaybackPlan plan, AudioTrack? playingAudio)
    {
        var source = Describe(
            AudioCodecName(playingAudio?.Codec) ?? AudioCodecName(plan.Source?.AudioCodec),
            ChannelName(playingAudio?.Channels is > 0 ? playingAudio.Channels : plan.Source?.AudioChannels));
        // Direct play converts nothing; its recipe names the planned track, which a local switch has left.
        var recipe = plan.Delivery is "original_http" or "progressive" ? null : plan.EffectiveRecipe;
        if (AudioCodecName(recipe?.AudioCodec) is not { } outputCodec) return source;
        var output = Describe(outputCodec, ChannelName(recipe!.AudioChannels));
        var sourceCodec = AudioCodecName(playingAudio?.Codec) ?? AudioCodecName(plan.Source?.AudioCodec);
        if (source is null || sourceCodec == outputCodec) return sourceCodec == outputCodec ? source ?? output : output;
        return source + " → " + output;

        static string? Describe(string? codec, string? channels) => codec is null && channels is null
            ? null : string.Join(" · ", new[] { codec, channels }.Where(part => part is not null));
    }

    /// <summary>TvPlayerHud.kt videoCodecShortName: "H.264" rather than "avc1.640029".</summary>
    public static string? VideoCodecName(string? codec)
    {
        var id = codec?.Trim().ToLowerInvariant();
        if (string.IsNullOrEmpty(id)) return null;
        id = id[(id.LastIndexOf('/') + 1)..];
        return id switch
        {
            _ when id.StartsWith("avc", StringComparison.Ordinal) || id == "h264" => "H.264",
            _ when id.StartsWith("hev", StringComparison.Ordinal) || id.StartsWith("hvc", StringComparison.Ordinal) || id is "hevc" or "h265" => "HEVC",
            _ when id.StartsWith("dvh", StringComparison.Ordinal) || id.StartsWith("dva", StringComparison.Ordinal) => "Dolby Vision",
            _ when id.StartsWith("av01", StringComparison.Ordinal) || id == "av1" => "AV1",
            _ when id.StartsWith("vp09", StringComparison.Ordinal) || id == "vp9" => "VP9",
            _ when id.StartsWith("vp08", StringComparison.Ordinal) || id == "vp8" => "VP8",
            _ when id.StartsWith("mp4v", StringComparison.Ordinal) || id == "mpeg4" => "MPEG-4",
            "mpeg2" or "mpeg2video" => "MPEG-2",
            "vc1" => "VC-1",
            _ => id.Split('.')[0].ToUpperInvariant(),
        };
    }

    public static string? AudioCodecName(string? codec) => codec?.Trim().ToLowerInvariant() switch
    {
        null or "" => null,
        "eac3" or "ec-3" => "Dolby Digital Plus",
        "ac3" or "ac-3" => "Dolby Digital",
        "truehd" => "Dolby TrueHD",
        "dts" or "dca" => "DTS",
        "aac" or "mp4a" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        "vorbis" => "Vorbis",
        var other when other.StartsWith("pcm", StringComparison.Ordinal) => "PCM",
        var other => other.ToUpperInvariant(),
    };

    private static string? ChannelName(long? channels) => channels switch
    {
        null or <= 0 => null,
        1 => "Mono",
        2 => "Stereo",
        6 => "5.1",
        8 => "7.1",
        var count => count.Value.ToString(CultureInfo.InvariantCulture) + " ch",
    };

    private static string? ResolutionName(long? height) => height switch
    {
        null or <= 0 => null,
        >= 2000 => "4K",
        >= 1000 => "1080p",
        >= 700 => "720p",
        var h => h.Value.ToString(CultureInfo.InvariantCulture) + "p",
    };
}
