using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>What the read of a page needs, from the list that takes its answer.</summary>
/// <param name="After">Null for the first page.</param>
/// <param name="Shown">The digest of the page on screen, when it is read again.</param>
/// <param name="Append">It is not for the query's first page.</param>
public sealed record GridRequest(int Generation, GridContinuation? After, string? Shown, bool Append);

/// <summary>
/// The cards a grid has loaded of its query, page by page, and where its reading stands, held by Rust
/// (native/bale-core/src/catalog/grid_list.rs). An answer counts once, and only while the list waits for it: not after its
/// query was replaced, nor after the page was left, nor once the list is disposed.
/// </summary>
public abstract class GridList : IDisposable
{
    private readonly BaleCoreGridList _list;

    private protected GridList(BaleCoreGridList list) => _list = list;

    private protected GridListState State { get; private set; } = GridListState.New;

    /// <summary>All cards loaded so far; null before the first page. What changes them disposes the ones before.</summary>
    public GridCards? Cards { get; private set; }

    public int Count => State.Count;
    public bool HasMore => State.HasMore;
    public bool HasLoaded => State.Loaded;
    public bool IsLoading => State.Loading is not null;

    /// <summary>The card menu set a title's flags, before the server has answered.</summary>
    public void SetFlags(PageFlags flags) => Step("flags", json =>
    {
        json.WriteString("content_id", flags.ContentId);
        json.WriteBoolean("in_watchlist", flags.InWatchlist);
        json.WriteBoolean("favorite", flags.Favorite);
        json.WriteBoolean("played", flags.Played);
        json.WriteBoolean("clear_progress", flags.ClearProgress);
    });

    /// <summary>The server refused the last flags of a title: its card is again what it was.</summary>
    public void RestoreFlags(string contentId) => Step("restore", json => json.WriteString("content_id", contentId));

    /// <summary>Leaving the page: no read that is under way counts any more, and the cards stay for the return.</summary>
    public void StopLoading() => Step("stop");

    public void Dispose()
    {
        _list.Dispose();
        Cards?.Dispose();
        Cards = null;
        State = GridListState.New;
    }

    /// <summary>The query changed, and its first page is not asked for yet.</summary>
    /// <param name="keep">The cards stay until that page is there.</param>
    private protected void ChangeQuery(bool keep) => Step("reset", json => json.WriteBoolean("keep", keep));

    /// <summary>Asks for the first page of a query.</summary>
    /// <param name="keep">As in <see cref="ChangeQuery"/>.</param>
    private protected GridRequest ReadFirst(bool keep)
    {
        Step("begin", json => json.WriteBoolean("keep", keep));
        return Asked() ?? throw new ObjectDisposedException(GetType().Name);
    }

    /// <summary>Asks for the next page: null while one is under way, at the end, and after a failure without <paramref name="retry"/>.</summary>
    private protected GridRequest? ReadNext(bool retry)
    {
        Step("more", json => json.WriteBoolean("retry", retry));
        return Asked();
    }

    /// <summary>The list that a second one starts from, to read its pages again.</summary>
    private protected BaleCoreGridList OpenAgain() => _list.OpenAgain();

    /// <summary>Asks for the next page of such a second list; null when it has the title or as much as it needs, and after a failure.</summary>
    private protected GridRequest? ReadAgain(string? title)
    {
        Step("again", json => json.WriteString("until", title));
        return Asked();
    }

    /// <summary>Takes the page a request asked for; false when it doesn't count.</summary>
    private protected bool Accept(GridRequest request, GridPageResult page)
    {
        Step("apply", json =>
        {
            json.WriteNumber("generation", request.Generation);
            json.WritePropertyName("next");
            if (page.Next is { } next) next.Next.WriteTo(json);
            else json.WriteNullValue();
            json.WriteString("digest", page.Digest);
            json.WriteBoolean("unchanged", page.Unchanged);
        }, page.Cards?.Page);
        return State.Accepted;
    }

    /// <summary>The read a request asked for failed; false when that doesn't count.</summary>
    /// <param name="notFound">The grid is gone from the server.</param>
    private protected bool AcceptFailure(GridRequest request, bool notFound = false)
    {
        Step("fail", json =>
        {
            json.WriteNumber("generation", request.Generation);
            json.WriteBoolean("not_found", notFound);
        });
        return State.Accepted;
    }

    private GridRequest? Asked() => State.Request is not { } read ? null
        : new(read.Generation, read.After is { } after ? new GridContinuation(after) : null, read.Shown, read.Append);

    private void Step(string step, Action<Utf8JsonWriter>? facts = null, BaleCorePage? page = null)
    {
        if (_list.IsClosed) return;
        (State, var changed) = _list.Step(step, facts, page);
        if (changed is null && State.HasPage) return;
        Cards?.Dispose();
        Cards = changed is null ? null : new GridCards(changed);
    }
}
