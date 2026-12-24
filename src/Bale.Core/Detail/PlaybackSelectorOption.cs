using System.Text.Json.Serialization;

namespace Bale.Core.Detail;

[JsonConverter(typeof(JsonStringEnumConverter<PlaybackSelectorKind>))]
public enum PlaybackSelectorKind
{
    [JsonStringEnumMemberName("version")] Version,
    [JsonStringEnumMemberName("audio")] Audio,
    [JsonStringEnumMemberName("subtitles")] Subtitles,
    [JsonStringEnumMemberName("edition")] Edition,
}

internal static class PlaybackSelectorKinds
{
    /// <summary>The kind as Rust names it (formatting/options.rs <c>SelectorKind</c>).</summary>
    public static string Word(this PlaybackSelectorKind kind) => kind switch
    {
        PlaybackSelectorKind.Edition => "edition",
        PlaybackSelectorKind.Version => "version",
        PlaybackSelectorKind.Audio => "audio",
        _ => "subtitles",
    };
}

/// <summary>
/// Menu identity is independent of display order (TvPlaybackSelectorRow.kt). A disabled option is listed dimmed,
/// out of focus and Select (TvAnchoredSelectorMenu.kt <c>enabled</c>).
/// </summary>
public sealed record PlaybackSelectorOption(string Title, string Detail, bool IsSelected,
    string? FileId = null, int? TrackIndex = null, string? EditionId = null, bool IsEnabled = true);
