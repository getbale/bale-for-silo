using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests;

/// <summary>
/// The return to History, Watchlist and Favorites (RustGridPage.RefreshReturnAsync): the pages on screen are read again up to
/// the one with the title that was opened, and the list stays as it is while they are the same.
/// </summary>
public sealed class GridReturnTests : IDisposable
{
    private readonly LoopbackApiServer _server;
    private readonly SiloClient _client;
    // What the server has, a string a page and a letter a title; null: the page can't be read.
    private string?[] _pages = ["ab", "cd", "ef", "g"];
    private string _favorites = "";

    public GridReturnTests()
    {
        _server = new LoopbackApiServer(request =>
        {
            var number = int.Parse(request.Query.GetValueOrDefault("cursor", "0"));
            if (_pages[number] is not { } titles) return (500, """{"title":"Down"}""");
            var hasMore = number + 1 < _pages.Length;
            return (200, JsonSerializer.Serialize(new
            {
                items = titles.Select(title => new
                {
                    content_id = title.ToString(), type = "movie", title = title.ToString(),
                    user_state = new { is_favorite = _favorites.Contains(title) },
                }),
                page = new { has_more = hasMore, next_cursor = hasMore ? (number + 1).ToString() : null },
            }));
        });
        _client = new SiloClient(_server.Uri, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"));
    }

    public void Dispose()
    {
        _client.Dispose();
        _server.Dispose();
    }

    private ICatalogGridSource Source(string kind) =>
        kind == "history" ? new HistoryCatalogSource() : LibraryCatalogSource.Personal(kind, _client.LibraryBrowse);

    /// <summary>One read of the page, as RustGridPage.LoadAsync does it.</summary>
    /// <param name="meanwhile">After the server has answered, before the list knows.</param>
    private async Task LoadAsync(ICatalogGridSource source, CatalogGridResults list, GridRequest request, Action? meanwhile = null)
    {
        try
        {
            using var page = await source.LoadPageAsync(_client.Grids, ArtworkWidths.Tv1080, request);
            meanwhile?.Invoke();
            Assert.True(list.Apply(request, page));
        }
        catch (ApiException)
        {
            Assert.True(list.Fail(request));
        }
    }

    /// <summary>The list after scrolling through its first three pages.</summary>
    private async Task<CatalogGridResults> ScrolledAsync(ICatalogGridSource source)
    {
        var list = new CatalogGridResults();
        for (var request = list.Begin(); request is not null; request = list.Count < 6 ? list.BeginMore() : null)
            await LoadAsync(source, list, request);
        Assert.Equal("abcdef", string.Concat(list.Cards.Ids()));
        return list;
    }

    /// <summary>
    /// Comes back to a title, as RustGridPage.RefreshReturnAsync does: gives the list that is on screen then, and how many
    /// pages were read for it.
    /// </summary>
    /// <param name="meanwhile">While the first page is on its way: the list on screen and the one that is read.</param>
    private async Task<(CatalogGridResults Shown, int Read)> ReturnAsync(ICatalogGridSource source, CatalogGridResults onScreen, string? title,
        Action<GridList[]>? meanwhile = null)
    {
        var asked = _server.Requests.Length;
        var fresh = onScreen.Refresh();
        while (fresh.ReadOn(title) is { } request)
        {
            await LoadAsync(source, fresh, request, () => meanwhile?.Invoke([onScreen, fresh]));
            meanwhile = null;
        }
        var stays = fresh.Same || fresh.Error is not null || fresh.LoadMoreError is not null;
        if (stays) fresh.Dispose();
        return (stays ? onScreen : fresh, _server.Requests.Length - asked);
    }

    [Theory]
    [InlineData("history", "a", 1)]
    [InlineData("history", "d", 2)]
    [InlineData("favorites", "f", 3)]
    [InlineData("watchlist", null, 1)]
    public async Task WhileNothingHasChangedTheListStaysAsItIs(string kind, string? title, int pages)
    {
        var source = Source(kind);
        using var list = await ScrolledAsync(source);
        var cards = list.Cards;

        var (shown, read) = await ReturnAsync(source, list, title);

        Assert.Same(list, shown);
        // Not redrawn, and with the pages behind the title's.
        Assert.Same(cards, shown.Cards);
        Assert.Equal(pages, read);
        await LoadAsync(source, shown, shown.BeginMore()!);
        Assert.Equal("abcdefg", string.Concat(shown.Cards.Ids()));
        Assert.False(shown.HasMore);
    }

    /// <param name="server">What the server has now, its pages apart.</param>
    /// <param name="shown">The cards of the new list.</param>
    /// <param name="focus">Whose card focus comes back to.</param>
    [Theory]
    [InlineData("the opened title is gone", "ab|de|fg", "c", 3, "abdefg", "d")]
    [InlineData("it is gone from the end", "ab|cd|e", "f", 3, "abcde", "e")]
    [InlineData("a change before its page", "ac|de|fg", "e", 2, "acde", "e")]
    [InlineData("a change on its page", "ab|dc|ef|g", "d", 2, "abdc", "d")]
    [InlineData("a new title at the top", "na|bc|de|fg", "a", 1, "na", "a")]
    [InlineData("the opened title is at the top now", "da|bc|ef|g", "d", 1, "da", "d")]
    [InlineData("a new title at the top, and it is on a later page", "na|bc|de|fg", "d", 3, "nabcde", "d")]
    [InlineData("fewer pages than before", "ab|c", "e", 2, "abc", "c")]
    [InlineData("nothing is left", "", "e", 1, "", null)]
    // As many pages as were on screen, not the rest of the list.
    [InlineData("it is gone from the first page of a longer list", "bc|de|fg|hi|jk|l", "a", 3, "bcdefg", "b")]
    public async Task FromTheFirstChangedPageOnTheListIsNew(string name, string server, string title, int pages, string shown, string? focus)
    {
        foreach (var kind in new[] { "history", "favorites" })
        {
            _pages = ["ab", "cd", "ef", "g"];
            var source = Source(kind);
            using var list = await ScrolledAsync(source);
            var index = list.Cards!.IndexOf(title);
            _pages = server.Split('|');

            var (fresh, read) = await ReturnAsync(source, list, title);
            using var _ = fresh;

            Assert.True(!ReferenceEquals(list, fresh) && shown == string.Concat(fresh.Cards.Ids()) && read == pages,
                $"{kind}, {name}: {string.Concat(fresh.Cards.Ids())} after {read}");
            Assert.Equal(focus, fresh.Cards!.ContentId(fresh.Cards.ReturnIndex(title, index)));
            // It goes on by itself, where it stopped.
            while (fresh.BeginMore() is { } more) await LoadAsync(source, fresh, more);
            Assert.Equal(server.Replace("|", ""), string.Concat(fresh.Cards.Ids()));
            Assert.Null(fresh.LoadMoreError);
        }
    }

    [Fact]
    public async Task AChangeBehindItsPageIsNotLookedFor()
    {
        var source = Source("history");
        using var list = await ScrolledAsync(source);
        _pages = ["ab", "cd", "x"];

        var (shown, read) = await ReturnAsync(source, list, "c");

        Assert.Same(list, shown);
        Assert.Equal(2, read);
        Assert.Equal("abcdef", string.Concat(shown.Cards.Ids()));
    }

    [Theory]
    [InlineData("ab")]
    [InlineData("xy")]
    public async Task AFailedSecondPageChangesNothingOnScreen(string first)
    {
        var source = Source("favorites");
        using var list = await ScrolledAsync(source);
        var cards = list.Cards;
        _pages = [first, null, "ef", "g"];

        var (shown, read) = await ReturnAsync(source, list, "d");

        Assert.Same(list, shown);
        Assert.Same(cards, shown.Cards);
        Assert.Equal(2, read);
        Assert.Null(shown.LoadMoreError);
        Assert.NotNull(shown.BeginMore());
    }

    /// <summary>A title is made a favorite in the card menu while the first page is on its way without it.</summary>
    /// <param name="title">A card of the page that is on its way, one of a page that is read next, and one of a page that isn't read.</param>
    [Theory]
    [InlineData("a", 1)]
    [InlineData("c", 2)]
    [InlineData("e", 1)]
    public async Task ACardMenusChangeDuringTheReadStaysUntilTheServerRefusesIt(string title, int pages)
    {
        var source = Source("history");
        using var list = await ScrolledAsync(source);

        var (shown, read) = await ReturnAsync(source, list, title == "c" ? "c" : "a", lists =>
        {
            foreach (var each in lists) each.SetFlags(new(title, InWatchlist: false, Favorite: true, Played: false, ClearProgress: false));
        });

        using var _ = shown;
        Assert.Equal(pages, read);
        // The page it is on was read whole after the change, without it.
        Assert.Equal(title == "c", !ReferenceEquals(list, shown));
        PageCard Card() => shown.Cards!.Card(shown.Cards.IndexOf(title))!;
        Assert.True(Card().Favorite);
        shown.RestoreFlags(title);
        Assert.False(Card().Favorite);
    }

    [Fact]
    public async Task AChangeTheServerRefusedDuringTheReadIsNotMadeAgain()
    {
        var source = Source("history");
        using var list = await ScrolledAsync(source);

        var (shown, _) = await ReturnAsync(source, list, "c", lists =>
        {
            foreach (var each in lists)
            {
                each.SetFlags(new("c", InWatchlist: false, Favorite: true, Played: false, ClearProgress: false));
                each.RestoreFlags("c");
            }
        });

        using var __ = shown;
        Assert.False(shown.Cards!.Card(2)!.Favorite);
    }

    [Fact]
    public async Task APageTheCardMenuChangedIsDrawnFromTheServersAnswer()
    {
        var source = Source("history");
        using var list = await ScrolledAsync(source);
        list.SetFlags(new("c", InWatchlist: false, Favorite: true, Played: false, ClearProgress: false));
        _favorites = "c";

        var (shown, read) = await ReturnAsync(source, list, "c");

        Assert.NotSame(list, shown);
        Assert.Equal(2, read);
        Assert.True(shown.Cards!.Card(2)!.Favorite);
        // From then on it is a page like any other.
        var (again, _) = await ReturnAsync(source, shown, "c");
        Assert.Same(shown, again);
        shown.Dispose();
    }
}
