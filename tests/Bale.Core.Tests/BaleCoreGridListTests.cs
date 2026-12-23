using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>The C# side of a grid's list; what its steps do is tested in native/bale-core/src/catalog/grid_list/tests.rs.</summary>
public sealed class BaleCoreGridListTests : IDisposable
{
    private readonly TestGridPages _pages = new();
    private readonly BaleCoreGridList _list = BaleCoreGridList.Open();

    public void Dispose()
    {
        _list.Dispose();
        _pages.Dispose();
    }

    private static Action<Utf8JsonWriter> Answer(GridListRequest request, GridPageResult page) => json =>
    {
        json.WriteNumber("generation", request.Generation);
        json.WritePropertyName("next");
        if (page.Next is { } next) next.Next.WriteTo(json);
        else json.WriteNullValue();
        json.WriteString("digest", page.Digest);
        json.WriteBoolean("unchanged", page.Unchanged);
    };

    private static void Keep(Utf8JsonWriter json) => json.WriteBoolean("keep", true);

    private GridListRequest Begin() => _list.Step("begin", Keep).State.Request!;

    [Fact]
    public async Task AnAnswersCardsAndContinuationComeBackAsTheyWereGiven()
    {
        var first = Begin();
        Assert.Equal(new GridListRequest(1, null, null, false), first);
        var page = await _pages.PageAsync(["a", "b"], next: "cursor");

        var (state, cards) = _list.Step("apply", Answer(first, page), page.Cards!.Page);
        // The list has its own.
        page.Cards.Dispose();

        Assert.True(state is { Count: 2, HasPage: true, HasMore: true, Loaded: true, Accepted: true, Loading: null, Failed: null });
        Assert.Equal(["a", "b"], cards!.Names(0));
        cards.Dispose();
        var more = _list.Step("more", json => json.WriteBoolean("retry", false));
        Assert.Null(more.Cards);
        Assert.Equal(GridListState.More, more.State.Loading);
        Assert.True(more.State.Request is { Generation: 1, Shown: null, Append: true });
        Assert.True(JsonElement.DeepEquals(page.Next!.Next, more.State.Request.After!.Value));
    }

    [Fact]
    public async Task ASecondListOutlivesTheOneItStartsFrom()
    {
        var page = await _pages.PageAsync(["a"]);
        var (_, cards) = _list.Step("apply", Answer(Begin(), page), page.Cards!.Page);
        page.Cards.Dispose();
        cards!.Dispose();

        using var second = _list.OpenAgain();
        _list.Dispose();
        var (state, again) = second.Step("again", json => json.WriteNull("until"));

        Assert.Equal(["a"], again!.Names(0));
        again.Dispose();
        Assert.True(state is { Same: true, Count: 1 });
        Assert.Equal(page.Digest, state.Request!.Shown);
    }

    [Fact]
    public void ABadStepThrowsWithoutItsWords()
    {
        var error = Assert.Throws<BaleCoreException>(() => _list.Step("more", json => json.WriteString("retry", "secret")));
        Assert.DoesNotContain("secret", error.Message);
        Assert.True(_list.Step("stop").State is { HasPage: false, Request: null });
    }

    [Fact]
    public async Task CardsAreFoundByTheirTitleThroughAllShelves()
    {
        using var titles = (await _pages.PageAsync(["a", "b", "c"])).Cards;
        Assert.Equal((0, 2, null), (titles!.Page.Index("a"), titles.Page.Index("c"), titles.Page.Index("x")));
        Assert.Equal(["b", "c"], titles.Page.Names(1));
        Assert.Empty(titles.Page.Names(3));

        using var shelves = (await _pages.CollectionsAsync(("One", ["a", "b"]), (null, ["b", "c"]))).Cards;
        Assert.Equal((1, 3), (shelves!.Page.Index("b"), shelves.Page.Index("c")));
        Assert.Equal(["b", "b", "c"], shelves.Page.Names(1));
    }
}
