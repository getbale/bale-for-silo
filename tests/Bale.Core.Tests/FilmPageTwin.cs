using System.Text.Json.Nodes;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Tests.Reference;
using Bale.Core.Tests.Reference.DetailLabels;

namespace Bale.Core.Tests;

/// <summary>
/// A film's page in Rust and the C# rules it was ported from (Reference/TitlePageChoiceReference.cs), side by side: every pick is
/// made in both, and what they save, say, offer and start must be the same. What happens to a page besides is TitlePageWalk's.
/// </summary>
internal sealed class FilmPageTwin : IDisposable
{
    private readonly ReferencePageChoice _before = new();

    public FilmPageTwin(CatalogItemDetail film)
    {
        ReferenceDisplay.Match = null;
        Page = new(TitleFilesReference.Read(TitleTestSupport.Json(film), "https://silo.example"));
    }

    public FilmPage Page { get; }

    /// <summary>What the viewer has chosen, as the C# rules keep it.</summary>
    public PlaybackSelection Picks => _before.Picks(Film);

    private ItemDetail Film => Page.Film;

    public void GoBy(AutoTracks? auto, DisplayVersionMatch? match = null)
    {
        (_before.Auto, ReferenceDisplay.Match) = (auto, match);
        Page.GoBy(auto, match);
    }

    /// <summary>A row of an open selector, or one that no title has. Returns whether there is something to save.</summary>
    public bool Pick(PlaybackSelectorKind kind, PlaybackSelectorOption row)
    {
        var (expected, _, isRefused) = _before.Pick(Film, kind, row);
        var save = Page.Pick(kind, row);
        var saved = save is null ? null : new JsonObject
        {
            ["owner_id"] = save.OwnerId, ["kind"] = save.Kind.Word(), ["body"] = save.Body is { } body ? JsonNode.Parse(body.GetRawText()) : null,
        };
        Assert.True(JsonNode.DeepEquals(expected, saved), $"saved before: {expected?.ToJsonString()}\nand now:      {saved?.ToJsonString()}");
        if (isRefused)
        {
            // The file has no such track: the page says so in place of its line, until the next action.
            Assert.Equal(string.Empty, Page.Details());
            Page.Tell(new TitlePageEvent.Alert(string.Empty));
        }
        return saved is not null;
    }

    /// <summary>Every row of every selector.</summary>
    public void CompareMenus()
    {
        foreach (var kind in Enum.GetValues<PlaybackSelectorKind>()) Assert.Equal(_before.Menu(kind, Film), Page.Menu(kind));
    }

    /// <summary>What the page says is chosen, and what Play starts: both as the C# rules have them.</summary>
    public (PlaybackSummaryValues Values, PlaybackSelection Start) CompareChoice()
    {
        var values = _before.Values(Film, play: null, playing: null, transitioning: false);
        Assert.Equal(_before.Rows(Film, Film, values), Page.Selectors());
        Assert.Equal(ReferencePageChoice.Line(values), Page.Details());
        var (start, now) = (_before.Launch(Film), Page.Launch());
        Assert.Equal((start, _before.StartsOver(Film)), (now.Selection, now.StartsOver));
        return (values, start);
    }

    public void Dispose()
    {
        ReferenceDisplay.Match = null;
        Page.Dispose();
    }
}
