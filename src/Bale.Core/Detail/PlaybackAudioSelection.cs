namespace Bale.Core.Detail;

/// <summary>The audio fields of shared/src/commonMain/kotlin/org/siloserver/silo/model/playback/PlaybackModels.kt's ClientCodecCapabilities.</summary>
public sealed record ClientAudioCapabilities(IReadOnlyList<string> DecodeCodecs, AudioPassthroughCapabilities? Passthrough = null);

public sealed record AudioPassthroughEntry(string Codec, IReadOnlyList<int> ChannelCounts);

public sealed record AudioPassthroughCapabilities(IReadOnlyList<string> Codecs, int MaxChannels = 2,
    IReadOnlyList<AudioPassthroughEntry>? Entries = null);

/// <summary>The language that Auto looks for among a file's audio tracks (native/bale-core/src/title_choice/auto_audio.rs).</summary>
public static class PlaybackAudioSelection
{
    /// <summary>android-shared/src/androidMain/kotlin/org/siloserver/silo/common/player/TrackSelectionPresets.kt.</summary>
    public static string? EffectivePreferredAudioLanguage(string? settingsLanguage, string? profileLanguage) =>
        NonBlank(settingsLanguage) ?? NonBlank(profileLanguage);

    private static string? NonBlank(string? value) => string.IsNullOrWhiteSpace(value) ? null : value.Trim();
}
