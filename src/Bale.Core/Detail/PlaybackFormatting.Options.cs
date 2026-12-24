using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Native;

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

/// <summary>Which selectors can open on the shown version, and the current edition's name.</summary>
public sealed record PlaybackSelectorStates(bool Version, bool Audio, bool Subtitles, bool Edition, string? EditionLabel)
{
    public static PlaybackSelectorStates None { get; } = new(false, false, false, false, null);

    public bool CanOpen(PlaybackSelectorKind kind) => kind switch
    {
        PlaybackSelectorKind.Edition => Edition,
        PlaybackSelectorKind.Version => Version,
        PlaybackSelectorKind.Audio => Audio,
        _ => Subtitles,
    };
}

public static partial class PlaybackFormatting
{
    /// <summary>
    /// Version/Audio/Subtitles remain focusable even when non-interactive; Edition appears only
    /// with distinct edition choices. Version counts edition-scoped files, not the global Auto row.
    /// Matches TvPlaybackSelectorRow.kt's TvPlaybackActionSelectors, not its older interactivity comment.
    /// Implemented in Rust (native/bale-core/src/formatting/options.rs), like the menus' rows.
    /// </summary>
    public static bool SelectorIsInteractive(PlaybackSelectorKind kind, ItemDetail? detail, PlaybackSelection selection) =>
        SelectorStates(detail, selection).CanOpen(kind);

    /// <summary>Every selector's <see cref="SelectorIsInteractive"/> in one call.</summary>
    public static PlaybackSelectorStates SelectorStates(ItemDetail? detail, PlaybackSelection selection) =>
        detail is null || detail.Versions.Count == 0 ? PlaybackSelectorStates.None
            : BaleCoreDetailLabels.SelectorStates(detail, selection);

    public static IReadOnlyList<PlaybackSelectorOption> SelectorOptions(PlaybackSelectorKind kind,
        ItemDetail detail, PlaybackSelection selection) => BaleCoreDetailLabels.SelectorMenu(kind, detail, selection).Options;

    /// <summary>The menu's rows, or null when <see cref="SelectorIsInteractive"/> says it can't open.</summary>
    public static IReadOnlyList<PlaybackSelectorOption>? InteractiveSelectorOptions(PlaybackSelectorKind kind,
        ItemDetail detail, PlaybackSelection selection) =>
        BaleCoreDetailLabels.SelectorMenu(kind, detail, selection) is { Interactive: true } menu ? menu.Options : null;

    /// <summary>strings.xml subtitle_track_unsupported_format (Android 461240c6d).</summary>
    public const string UnsupportedSubtitleFormat = "Unsupported format";

    /// <summary>
    /// PlaybackSubtitleChoices.kt isUnplayableSubtitle (Android 461240c6d): an embedded track with no codec is one
    /// the server's probe did not recognise (a Matroska S_TEXT/WEBVTT track, for one), so no route can send or
    /// burn it in and a start that names it is refused. Only embedded tracks: a downloaded one can arrive without
    /// a codec and still play. Listed disabled, never auto-picked; the row stays so combined indexes keep their places.
    /// </summary>
    public static bool IsUnplayableSubtitle(VersionSubtitleTrack track) => track.External != true && string.IsNullOrWhiteSpace(track.Codec);
}
