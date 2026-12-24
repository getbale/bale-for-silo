using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Detail;

/// <summary>
/// The files of a loaded title, which stay in Rust: it reads the server's lists when something first asks about them (Home
/// loads many titles it only shows), and answers what the player and its rules need of them.
/// </summary>
public sealed class TitleFiles
{
    private readonly Lazy<CatalogItemDetail?> _lists;

    internal TitleFiles(BaleCorePage title)
    {
        Title = title;
        _lists = new(title.Playback);
    }

    /// <summary>A title without any.</summary>
    public static TitleFiles None { get; } = new(BaleCorePage.OpenTitle("{}"u8, string.Empty));

    /// <summary>The title itself.</summary>
    internal BaleCorePage Title { get; }

    /// <summary>What the player reads of the file it plays; null for one the title doesn't list.</summary>
    public PlayedFile? Played(string? fileId) => Title.PlayedFile(fileId);

    /// <summary>
    /// The file's markers as the title names them: the first occurrence of each kind (the catalog read carries no
    /// marker_segments).
    /// </summary>
    public MarkerTimeline Markers(string? fileId) => Title.FileMarkers(fileId);

    /// <summary>
    /// The Audio or Subtitles rows of a running player: the page's rows without Auto, since a pick there names a track or
    /// Off. <paramref name="playing"/> is what plays now.
    /// </summary>
    public IReadOnlyList<PlaybackSelectorOption> Tracks(PlaybackSelectorKind kind, PlaybackSelection playing) =>
        Ask("tracks", writer =>
        {
            writer.WriteString("kind", kind.Word());
            writer.Text("file", playing.FileId);
            writer.Number("audio", playing.AudioIndex);
            writer.Number("subtitle", playing.SubtitleIndex);
            WriteDisplayMatch(writer);
        }, BaleCoreJson.Default.PlaybackSelectorOptionArray);

    /// <summary>What a start of this title that no title page chose sends: Auto's file and tracks, as its page would.</summary>
    /// <param name="auto">Null while that isn't known: the server chooses the tracks.</param>
    /// <param name="fileId">The file to play. One that the title doesn't list leaves it to Auto.</param>
    public PlaybackSelection Launch(AutoTracks? auto, string? fileId = null) => Ask("launch", writer =>
    {
        writer.WriteStartObject("viewer");
        WriteDisplayMatch(writer);
        if (auto is null) writer.WriteNull("auto");
        else writer.Record("auto", auto, TitlePageJson.Default.AutoTracks);
        writer.WriteEndObject();
        writer.Text("file", fileId);
    }, BaleCoreJson.Default.PlaybackLaunch).Selection;

    /// <summary>The file a start with these picks names on this console, or why there is none.</summary>
    internal TitleStartFile Start(PlaybackSelection picks, DeviceCapabilities device) => Ask("start", writer =>
    {
        writer.Text("file", picks.FileId);
        writer.Text("edition", picks.EditionId);
        WriteDisplayMatch(writer);
        writer.Record("device", device, BaleCoreJson.Default.DeviceCapabilities);
    }, BaleCoreJson.Default.TitleStartFile);

    /// <summary>A question whose argument object <paramref name="write"/> fills.</summary>
    internal TResult Ask<TResult>(string name, Action<Utf8JsonWriter> write, JsonTypeInfo<TResult> resultType) =>
        Title.Ask(name, write, resultType)!;

    /// <summary>The server's lists, for the title page's rules that are still C#.</summary>
    internal IReadOnlyList<FileVersion> Versions => _lists.Value?.Versions ?? [];

    internal IReadOnlyList<PlaybackVariant> PlaybackVariants => _lists.Value?.PlaybackVariants ?? [];

    private static void WriteDisplayMatch(Utf8JsonWriter writer)
    {
        if (DisplayVersionMatch.Current is { } match) writer.Record("match", match, BaleCoreJson.Default.DisplayVersionMatch);
        else writer.WriteNull("match");
    }
}

/// <summary>What the player reads of the file it plays.</summary>
/// <param name="Chapters">In the server's order.</param>
/// <param name="AudioTracks">In the server's order: a track's place is its ordinal.</param>
public sealed record PlayedFile(PlayedChapter[] Chapters, PlayedAudioTrack[] AudioTracks, int VideoTrackCount);

public sealed record PlayedChapter(double? StartSeconds, string? Title, string? ThumbnailUrl);

public sealed record PlayedAudioTrack(string? Language, string? Codec, long? Channels);
