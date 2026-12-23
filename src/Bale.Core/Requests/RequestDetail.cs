using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Requests;

/// <summary>
/// A title that can be requested, read and held by Rust (native/bale-core/src/request_calls/detail_page.rs). Only an
/// answered follow and a newer read (<see cref="Renew"/>) change it: how the viewer's own request for it stands, each
/// drawing finds out anew. Whoever asked for it disposes it: then it has nothing to show.
/// </summary>
public sealed class RequestDetail : IDisposable
{
    private readonly Lock _gate = new();
    private BaleCorePage? _page;

    internal RequestDetail(BaleCorePage page, string mediaType, long tmdbId)
    {
        _page = page;
        MediaType = mediaType;
        TmdbId = tmdbId;
    }

    /// <summary>"movie" or "series".</summary>
    public string MediaType { get; }

    public long TmdbId { get; }

    /// <summary>The page as the title stands at this moment; null once disposed.</summary>
    /// <param name="submitting">The viewer's request is on its way.</param>
    /// <param name="cancelling">Its cancellation is.</param>
    /// <param name="alert">Why the last action failed.</param>
    public RequestDrawing? Draw(bool submitting = false, bool cancelling = false, string? alert = null) =>
        Ask(page => page.RequestDrawing(new(Days(page), submitting, cancelling, alert)));

    /// <summary>What a press of Request sends; null while the title can't be requested.</summary>
    public NewRequest? NewRequest() =>
        Ask(page => page.NewRequest() is { ValueKind: JsonValueKind.Object } title ? new NewRequest(title) : null);

    /// <summary>The whole text behind the synopsis the hero shows; null without one.</summary>
    public SynopsisReaderContent? Reader() => Ask(page => page.RequestReader());

    /// <summary>The address behind each picture key of a drawing, null for a key it doesn't have.</summary>
    public Uri?[] Pictures(string[] keys) => Ask(page => page.Pictures(keys)) ?? new Uri?[keys.Length];

    /// <summary>The list with this title's hero on a card; null once disposed.</summary>
    internal BaleCorePage? HeroOn(BaleCorePage list, string card, Uri? logo) =>
        Ask(page => list.WithRequestTitle(card, page, logo));

    /// <param name="answered">See <see cref="BaleCorePage.WithFollow"/>.</param>
    internal void Follow(JsonElement answered)
    {
        lock (_gate)
        {
            if (_page is not { } before) return;
            _page = before.WithFollow(answered);
            before.Dispose();
        }
    }

    /// <summary>
    /// Shows the title as <paramref name="read"/> has it from now on, and disposes that one. A follow that is still under way
    /// then changes what was read meanwhile.
    /// </summary>
    public void Renew(RequestDetail read)
    {
        var page = read.Release();
        lock (_gate)
        {
            // Once disposed it stays empty, and what was read goes.
            if (_page is not null) (_page, page) = (page, _page);
        }
        page?.Dispose();
    }

    public void Dispose() => Release()?.Dispose();

    private BaleCorePage? Release()
    {
        lock (_gate)
        {
            var page = _page;
            _page = null;
            return page;
        }
    }

    private T? Ask<T>(Func<BaleCorePage, T?> question)
    {
        lock (_gate) return _page is { } page ? question(page) : default;
    }

    /// <summary>The viewer's region and time zone are the console's to know.</summary>
    private static Dictionary<string, string> Days(BaleCorePage page)
    {
        var days = new Dictionary<string, string>();
        foreach (var time in page.RequestDates())
            if (RequestPresentation.Day(LandingRows.Stamp(time)) is { } day) days[time] = day;
        return days;
    }
}

/// <summary>A title as a request for it names it (<see cref="RequestDetail.NewRequest"/>).</summary>
public sealed class NewRequest
{
    internal NewRequest(JsonElement title) => Title = title;

    /// <summary>Rust's own; handed back unchanged.</summary>
    internal JsonElement Title { get; }
}

/// <summary>What Request Detail shows, and what its keys need to know of that.</summary>
/// <param name="Drawing">What bale_ui_detail_set reads.</param>
/// <param name="Library">The title of the library that "Open in Library" opens.</param>
/// <param name="Cancel">The id of the request that "Cancel request" takes back; null while it can't be.</param>
/// <param name="Actions">The buttons, as they stand in the row.</param>
/// <param name="Cards">"More like this".</param>
public sealed record RequestDrawing(JsonElement Drawing, string? Library, string? Cancel, RequestDetailAction[] Actions, RequestDetailCard[] Cards);

/// <param name="Kind">"request", "requesting", "request-again", "open", "status", "cancel" or "follow".</param>
/// <param name="Icon">Of the status pill: "clock", "download" or "info".</param>
/// <param name="On">The title is followed: the button ends that.</param>
/// <param name="Focusable">The status pill only says something and takes no focus (PM-Req-1).</param>
public sealed record RequestDetailAction(string Kind, string Label, string? Icon, bool On, bool Focusable);

/// <param name="Library">The title of the library that Select opens; null: Select opens the title's request page.</param>
public sealed record RequestDetailCard(string Key, string? Library, string Type, long TmdbId);
