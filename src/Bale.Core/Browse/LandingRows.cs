using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// The rows of a landing page, held by Rust. They never change: an edit answers with new rows that share the untouched
/// cards. Whoever makes them, or takes a <see cref="Hold"/> of them, disposes them once; the last one lets them go.
/// </summary>
public sealed class LandingRows : IDisposable
{
    /// <summary>What a library's page says when its rows are <see cref="Incomplete"/>.</summary>
    public const string IncompleteWarning = "Some shelves could not be fully loaded for this media type. Retry or open Browse.";

    private IReadOnlyList<PageRow>? _rows;
    private int _holds = 1;

    internal LandingRows(BaleCorePage page, bool incomplete, string? digest)
    {
        Page = page;
        Incomplete = incomplete;
        Digest = digest;
    }

    internal BaleCorePage Page { get; }

    /// <summary>What the rows were built from. Edited rows have none, so the next read always replaces them.</summary>
    internal string? Digest { get; }

    /// <summary>Some row could not be read to its end.</summary>
    public bool Incomplete { get; }

    public IReadOnlyList<PageRow> Rows => _rows ??= Page.Rows();

    /// <summary>A page without rows.</summary>
    public static LandingRows Empty() =>
        new(BaleCorePage.OpenSections("{}"u8, new(string.Empty, null, true, PageSectionsOptions.EpisodeImagesName(default),
            new Dictionary<string, string>(), null)), incomplete: false, digest: null);

    /// <summary>These rows for one more user, who disposes them too: a menu or a read that outlasts their time on screen.</summary>
    public LandingRows Hold()
    {
        var holds = Volatile.Read(ref _holds);
        while (true)
        {
            ObjectDisposedException.ThrowIf(holds <= 0, this);
            var seen = Interlocked.CompareExchange(ref _holds, holds + 1, holds);
            if (seen == holds) return this;
            holds = seen;
        }
    }

    public void Dispose()
    {
        if (Interlocked.Decrement(ref _holds) == 0) Page.Dispose();
    }

    /// <summary>The facts of one card, or null where there is none.</summary>
    public PageCard? Card(int row, int column) => Page.Card(row, column);

    /// <summary>One card for the menu, the reader, the player and the hero, or null where there is none.</summary>
    public MediaCard? MediaCard(int row, int column) => Page.Card(row, column) is { } card ? ToMediaCard(card) : null;

    /// <summary>What bale_ui_landing_set_rows reads, in Rust's own buffer: dispose it after handing it on.</summary>
    /// <param name="overlays">Null: no badges.</param>
    /// <param name="remembered">Row id to the card focus was last on.</param>
    public BaleCoreBuffer Landing(LayoutTokens tokens, CardOverlayPreferences? overlays, double rasterScale,
        IReadOnlyDictionary<string, PageRowFocus> remembered) =>
        Page.Landing(new(overlays?.Native, tokens.Poster.Width, tokens.Wide.Width, rasterScale, remembered,
            Page.Languages().ToDictionary(code => code, code => CardOverlayValues.LanguageName(code) ?? code)));

    /// <summary>The address behind each of the landing's picture keys, null for a key it doesn't have.</summary>
    public Uri?[] Pictures(string[] keys) => Page.Pictures(keys);

    /// <summary>
    /// Where focus goes: to the remembered card, else the nearest; null without one, for the first row, on the card its
    /// focus was on.
    /// </summary>
    public (int Row, int Column)? Focus(BrowseReturnTarget? remembered) =>
        Page.Focus(remembered) is { } position ? (position.Row, position.Column) : null;

    /// <summary>What to remember about the card at this place, or null where there is none.</summary>
    public BrowseReturnTarget? Target(int row, int column) => Page.Target(row, column);

    /// <summary>The titles whose details the hero may need next: this card's and its neighbours', with an episode's series.</summary>
    public string[] TitlesAround(int row, int column) => Page.Around(row, column);

    /// <summary>The first title whose best file is AV1, from the top row on; null when there is none.</summary>
    public Av1Title? Av1Title() => Page.Av1Title();

    /// <summary>What the Home rows editor shows of each row.</summary>
    public LandingRowPreview[] Previews() => Page.Previews();

    /// <summary>The rows with a title's flags set on every card it has.</summary>
    public LandingRows WithFlags(PageFlags flags) => Edited(Page.WithFlags(flags));

    /// <summary>The rows with a title's cards as <paramref name="other"/> has them: the rollback of a failed edit.</summary>
    public LandingRows WithCardsFrom(LandingRows other, string contentId) => Edited(Page.WithCardsFrom(other.Page, contentId));

    /// <summary>
    /// The rows without a dismissed card in the progress rows (<see cref="HomeCardDismissal"/>): the one at this place in
    /// <paramref name="pressed"/>, the rows on screen when it was dismissed.
    /// </summary>
    public LandingRows WithoutDismissed(LandingRows pressed, int row, int column) => Edited(Page.WithoutDismissed(pressed.Page, row, column));

    private LandingRows Edited(BaleCorePage page) => new(page, Incomplete, digest: null);

    /// <summary>The facts under <see cref="MediaCard"/>'s names; what no landing reads of it stays empty.</summary>
    private static MediaCard ToMediaCard(PageCard card) => new(card.ContentId, card.Type, card.Title, Subtitle: null, card.ImageUrl,
        card.BackdropUrl, card.LogoUrl, card.Overview, Meta: null, card.Progress, RemainingMinutes: null, card.PlayContentId, card.SeriesId,
        Badges: Array.Empty<string>(), EpisodeCode: null, card.EpisodeTitle, RuntimeText: null)
    {
        Flags = new(card.InWatchlist, card.Favorite, card.Played),
        Collection = card.Collection,
        PositionSeconds = card.PositionSeconds,
        EpisodesLeft = card.EpisodesLeft,
        ProgressUpdatedAt = Stamp(card.ProgressUpdatedAt),
        CompactMetadata = card.Metadata is { } metadata
            ? new HeroMetadata(metadata.ContentRating, metadata.Leading, metadata.Ratings, metadata.Trailing) : null,
        OverlayResolution = card.Resolution,
        OverlayAudioChannels = card.AudioChannels,
    };

    /// <summary>As the generated client reads a time: DateTimeOffset.Parse would round a ninth digit up.</summary>
    private static DateTimeOffset? Stamp(string? text)
    {
        if (text is null) return null;
        var json = new Utf8JsonReader(JsonSerializer.SerializeToUtf8Bytes(text.Trim(), BaleCoreJson.Default.String));
        json.Read();
        return json.TryGetDateTimeOffset(out var stamp) ? stamp : null;
    }
}
