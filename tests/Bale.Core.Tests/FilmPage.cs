using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>
/// The page of a title that plays itself, without the app around it: what it says, offers, saves and starts for its viewer. An
/// episode is one too when it can't name its series or its season.
/// </summary>
internal sealed class FilmPage : IDisposable
{
    private readonly BaleCoreTitlePage _page = BaleCoreTitlePage.Open();

    public FilmPage(ItemDetail film)
    {
        Film = film;
        var title = Tell(new TitlePageEvent.Open(film.ContentId, film.Type, null, null)).OfType<TitlePageStep.Read>().Single(part => part.What == "title");
        _page.Step(new TitlePageEvent.Answer(title.Ask), film.Files.Title);
    }

    /// <summary>The page of a film that has these files and nothing else.</summary>
    public static FilmPage Of(params IEnumerable<FileVersion> files) =>
        new(TitleTestSupport.Title(new() { ContentId = "film", Type = "movie", Versions = [.. files] }));

    public ItemDetail Film { get; }

    /// <summary>Whose tracks a pick saves.</summary>
    public string Owner => _page.Ids()!.Owner;

    public TitlePageStep[] Tell(TitlePageEvent happened) => _page.Step(happened);

    /// <summary>What Auto goes by.</summary>
    /// <param name="auto">Null until the viewer's settings are read.</param>
    public void GoBy(AutoTracks? auto, DisplayVersionMatch? match = null) => Tell(new TitlePageEvent.Viewer(
        match is null ? null : JsonSerializer.SerializeToElement(match, BaleCoreJson.Default.DisplayVersionMatch), auto));

    /// <summary>The rows of a selector; null when it can't open.</summary>
    public PlaybackSelectorOption[]? Menu(PlaybackSelectorKind kind) => _page.Menu(kind);

    /// <summary>The selectors that can open, as "…" lists them.</summary>
    public (PlaybackSelectorKind Kind, string Label, string? Value)[] Selectors()
    {
        var more = _page.More();
        return more.Rows[..more.DividerBefore].Select(row => (row.Selector!.Value, row.Label, row.Value)).ToArray();
    }

    /// <summary>What "…" says is chosen; null when that selector can't open.</summary>
    public string? Value(PlaybackSelectorKind kind) => Selectors().FirstOrDefault(row => row.Kind == kind).Value;

    /// <summary>The line that names the tracks and the quality.</summary>
    public string Details()
    {
        using var drawing = _page.DrawTop(new(Preferences: null, PosterWidth: 200, RasterScale: 1, new DateOnly(2026, 12, 25)));
        using var top = JsonDocument.Parse(drawing.Span.ToArray());
        return top.RootElement.GetProperty("hero").TryGetProperty("details", out var line) ? line.GetString()! : string.Empty;
    }

    /// <summary>Chooses a row. Returns what the server is told; null for a file and an edition, which are for this visit alone.</summary>
    public TitlePageStep.Save? Pick(PlaybackSelectorKind kind, PlaybackSelectorOption row) =>
        Tell(new TitlePageEvent.Pick(kind, row.FileId, row.EditionId, row.TrackIndex)).OfType<TitlePageStep.Save>().SingleOrDefault();

    /// <param name="track">Null: back to Auto.</param>
    public TitlePageStep.Save? PickTrack(PlaybackSelectorKind kind, int? track) => Pick(kind, new(string.Empty, string.Empty, false, TrackIndex: track));

    public void PickFile(string? file) => Pick(PlaybackSelectorKind.Version, new(string.Empty, string.Empty, false, FileId: file));

    /// <summary>What Play starts.</summary>
    public PlaybackLaunch Launch() => _page.Launch(Film.Files.Title);

    public void Dispose() => _page.Dispose();
}
