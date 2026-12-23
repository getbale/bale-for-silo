using Bale.Core.Native;

namespace Bale.Core.Requests;

/// <summary>
/// The rows of the Requests page, read and held by Rust (native/bale-core/src/request_calls/requests_page.rs): the viewer's
/// own requests, then the discover shelves. The page that asked for them uses them on its own thread and disposes them.
/// </summary>
public sealed class RequestRows : IDisposable
{
    private readonly BaleCorePage _read;

    /// <summary><see cref="_read"/>, or the same rows with the titles that were read for a card's hero.</summary>
    private BaleCorePage _shown;

    internal RequestRows(BaleCorePage page)
    {
        _read = _shown = page;
        Rows = page.RequestRows();
    }

    public IReadOnlyList<RequestRowFacts> Rows { get; }

    /// <summary>
    /// The same place in these rows. A card that is gone, cancelled or removed, hands focus to the one in its place, a row
    /// that is gone to the first row (TvRequestsPage.kt).
    /// </summary>
    public RequestsFocus Focus(RequestsFocus before) => _shown.RequestsFocus(before);

    /// <summary>What bale_ui_landing_set_rows reads, in Rust's own buffer: dispose it after use.</summary>
    public BaleCoreBuffer Draw(RequestsFocus focus) => _shown.RequestsDrawing(focus);

    /// <summary>What opening a card and holding Select on it need at this moment; null where there is none.</summary>
    public RequestCard? Card(int row, int column) => row < 0 || column < 0 ? null : _shown.RequestCard(row, column);

    /// <summary>Whether a request is one of the cards.</summary>
    public bool Lists(string request) => _shown.ListsRequest(request);

    /// <summary>The address behind each picture key of a drawing, null for a key it doesn't have.</summary>
    public Uri?[] Pictures(string[] keys) => _shown.Pictures(keys);

    /// <summary>Gives a card the hero of its title.</summary>
    /// <param name="logo">Of the same title in the library.</param>
    /// <returns>What bale_ui_landing_set_hero reads, in Rust's own buffer; null when the card has that hero already.</returns>
    public BaleCoreBuffer? SetTitle(string card, RequestDetail title, Uri? logo)
    {
        if (title.HeroOn(_shown, card, logo) is not { } next) return null;
        using var before = _shown.RequestHero(card);
        Show(next);
        var hero = next.RequestHero(card);
        if (!hero.Span.SequenceEqual(before.Span)) return hero;
        hero.Dispose();
        return null;
    }

    /// <summary>Every card has the hero it was read with again.</summary>
    public void ForgetTitles() => Show(_read);

    public void Dispose()
    {
        Show(_read);
        _read.Dispose();
    }

    private void Show(BaleCorePage page)
    {
        if (!ReferenceEquals(_shown, _read)) _shown.Dispose();
        _shown = page;
    }
}

/// <param name="Cards">How many cards it has.</param>
public sealed record RequestRowFacts(string Key, int Cards);

/// <summary>What opening a card and holding Select on it need.</summary>
/// <param name="Type">"movie" or "series" as the server names it; empty when it doesn't say.</param>
/// <param name="Library">The title of the library that Select opens.</param>
/// <param name="HasRequestPage">Else Select opens the title's request page, which TV has for this type.</param>
/// <param name="Offer">What can be done about the request; null without one of the viewer's own, or while a change of it is under way.</param>
public sealed record RequestCard(string Key, string Title, string Type, long TmdbId, string? Library, bool HasRequestPage, RequestOffer? Offer);

/// <param name="Action"><see cref="Cancel"/> or <see cref="Remove"/>.</param>
/// <param name="Id">The request's.</param>
/// <param name="Status">How it stands, in words.</param>
public sealed record RequestOffer(string Action, string Id, string Status)
{
    /// <summary>The request waits, and can be taken back.</summary>
    public const string Cancel = "cancel";

    /// <summary>It failed and delivered nothing: the list needn't keep it.</summary>
    public const string Remove = "remove";
}
