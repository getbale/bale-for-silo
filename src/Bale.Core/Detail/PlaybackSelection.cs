namespace Bale.Core.Detail;

/// <summary>
/// What a start plays (native/bale-core/src/title_choice.rs decides it). Null = Auto; audio is an ordinal, subtitles are
/// combined external-first indexes. EditionId is the viewer's Edition pick (an edition key); Version Auto picks inside it.
/// </summary>
public sealed record PlaybackSelection(string? FileId = null, int? AudioIndex = null, int? SubtitleIndex = null,
    string? EditionId = null)
{
    public static PlaybackSelection Auto { get; } = new();
}
