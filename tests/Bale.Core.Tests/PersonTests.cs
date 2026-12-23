using System.Globalization;
using System.Net;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.People;

namespace Bale.Core.Tests;

public class PersonFeedTests
{
    private static readonly DateOnly Today = new(2026, 10, 31);

    private static Task<GridPageResult> WorksAsync(TestSilo silo, string personId, PersonMediaFilter filter, GridPageResult? before = null,
        bool showAudiobooks = true, CancellationToken cancellationToken = default) => silo.Client.Grids.PersonAsync(personId, filter.Type,
            showAudiobooks, ArtworkWidths.Tv1080, before?.Next, cancellationToken: cancellationToken);

    /// <summary>
    /// The filters of the person "p" and what was asked for them, all at once: the libraries, and one title of each type.
    /// </summary>
    private static async Task<(IReadOnlyList<PersonMediaFilter> Filters, LoopbackApiRequest[] Probes)> FiltersAsync(
        (int Status, string Json) libraries, Func<string, (int Status, string Json)> probe)
    {
        using var server = new LoopbackApiServer(request => request.Path.EndsWith("/user/libraries", StringComparison.Ordinal)
            ? libraries : probe(request.Query["type"]));
        using var client = new SiloClient(server.Uri, new ClientIdentity("d", "Test", "xbox", "Bale"));
        var filters = await client.Grids.PersonFiltersAsync("p");
        Assert.Single(server.Requests, request => request.Path.EndsWith("/user/libraries", StringComparison.Ordinal));
        return (filters, server.Requests.Where(request => request.Query.ContainsKey("type")).ToArray());
    }

    [Fact]
    public async Task ProfileUsesTypedPersonEndpointAndNormalizesPresentationFields()
    {
        using var silo = new TestSilo("""{"id":"person-7","name":"A Person","photo_url":"/art/person.jpg","bio":" A biography... ","birth_date":"1940-04-25","death_date":"2020-03-24","birthplace":"New York"}""");

        var person = await silo.Client.Grids.PersonProfileAsync("person-7", Today);

        Assert.Equal("/api/v2/catalog/people/person-7", Assert.Single(silo.Requests).Path);
        Assert.Equal("person-7", person.Id);
        Assert.Equal("A Person", person.Name);
        Assert.Equal(new Uri(silo.Client.Server, "/art/person.jpg"), person.Photo);
        Assert.Equal("A biography.", person.Bio);
        Assert.Equal(["Born Apr 25, 1940", "Died Mar 24, 2020 (age 79)", "New York"], person.Metadata);
    }

    [Fact]
    public async Task ProfileRetainsRequestedOpaqueIdWhenServerOmitsIt()
    {
        using var silo = new TestSilo("{}");
        var person = await silo.Client.Grids.PersonProfileAsync("opaque-id", Today);
        Assert.Equal("opaque-id", person.Id);
        Assert.Equal("", person.Name);
        Assert.Null(person.Bio);
        Assert.Null(person.Photo);
        Assert.Empty(person.Metadata);
    }

    [Fact]
    public async Task WorksUseSixtyItemPersonCursorPagesWithoutSearchQueryOrOffset()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"m1","type":"movie"}],"total":100,"page":{"has_more":true,"next_cursor":"opaque +/=?&"}}""",
            """{"items":[{"content_id":"m2","type":"movie"}],"total":100,"page":{"has_more":false}}""");

        using var first = await WorksAsync(silo, "person-7", PersonMediaFilter.Movies);
        using var last = await WorksAsync(silo, "person-7", PersonMediaFilter.Movies, first);

        Assert.Equal("m1", Assert.Single(first.Cards.Ids()));
        Assert.Equal(100, first.Total);
        Assert.Equal("m2", Assert.Single(last.Cards.Ids()));
        Assert.Null(last.Next);
        var query = silo.Requests[0].Query;
        Assert.Equal("person", query["source"]);
        Assert.Equal("person-7", query["person_id"]);
        Assert.Equal("movie", query["type"]);
        Assert.Equal("60", query["limit"]);
        Assert.Equal("208", query["poster_width"]);
        Assert.False(query.ContainsKey("q"));
        Assert.False(query.ContainsKey("cursor"));
        Assert.False(query.ContainsKey("seek"));
        Assert.Equal("opaque +/=?&", silo.Requests[1].Query["cursor"]);
    }

    [Fact]
    public async Task AllWorksDrainHiddenReadingPagesAndHonorAudiobookVisibility()
    {
        const string visiblePage = """{"items":[{"content_id":"a","type":"audiobook"},{"content_id":"s","type":"series"}],"page":{"has_more":false}}""";
        using var silo = new TestSilo(
            """{"items":[{"content_id":"b","type":"ebook"},{"content_id":"c","type":"comic"},{"content_id":"m","type":"manga"}],"page":{"has_more":true,"next_cursor":"after-reading"}}""",
            visiblePage, visiblePage);

        using var all = await WorksAsync(silo, "p", PersonMediaFilter.All);
        using var withoutAudiobooks = await WorksAsync(silo, "p", PersonMediaFilter.All, showAudiobooks: false);

        Assert.Equal(["a", "s"], all.Cards.Ids());
        Assert.Equal("after-reading", silo.Requests[1].Query["cursor"]);
        Assert.False(silo.Requests[0].Query.ContainsKey("type"));
        Assert.Equal("s", Assert.Single(withoutAudiobooks.Cards.Ids()));
    }

    [Fact]
    public async Task PersonPagingRejectsRepeatedCursor()
    {
        using var silo = new TestSilo(
            """{"items":[{"content_id":"1","type":"movie"}],"page":{"has_more":true,"next_cursor":"same"}}""",
            """{"items":[{"content_id":"2","type":"movie"}],"page":{"has_more":true,"next_cursor":"same"}}""");
        using var first = await WorksAsync(silo, "p", PersonMediaFilter.All);
        await Assert.ThrowsAsync<InvalidDataException>(() => WorksAsync(silo, "p", PersonMediaFilter.All, first));
    }

    [Fact]
    public async Task FiltersRequireLibrariesForOptionalTypesAndHideSuccessfulEmptyProbes()
    {
        var (filters, probes) = await FiltersAsync((200, """{"items":[{"type":"audiobooks"}]}"""),
            type => (200, type switch { "movie" => """{"total":2}""", "series" => """{"total":0}""", "audiobook" => """{"total":1}""", _ => """{"total":5}""" }));

        Assert.Equal([PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Audiobooks], filters);
        Assert.Equal(["audiobook", "movie", "music", "series"], probes.Select(request => request.Query["type"]).Order());
        foreach (var query in probes.Select(request => request.Query))
        {
            Assert.Equal("person", query["source"]);
            Assert.Equal("p", query["person_id"]);
            Assert.Equal("1", query["limit"]);
        }
    }

    [Fact]
    public async Task EmptyLibraryAccessHidesOptionalFiltersEvenWhenTheyHaveContent() =>
        Assert.Equal([PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Series],
            (await FiltersAsync((200, """{"items":[]}"""), _ => (200, """{"total":1}"""))).Filters);

    [Fact]
    public async Task FailedLibraryAndTypeProbesRetainFiltersRatherThanHideUnknownContent()
    {
        var failed = (500, """{"status":500}""");
        var (filters, _) = await FiltersAsync(failed,
            type => type switch { "movie" => failed, "series" => (200, """{"total":0}"""), _ => (200, """{"total":1}""") });
        Assert.Equal([PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Audiobooks, PersonMediaFilter.Music], filters);
    }

    [Fact]
    public async Task CastWithPersonIdDoesNotSearch()
    {
        using var silo = new TestSilo();
        Assert.Equal("opaque-id", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null) { PersonId = "opaque-id" }));
        Assert.Empty(silo.Requests);
    }

    [Fact]
    public async Task CastLookupPrefersExactCaseInsensitiveNameThenServerFirstResult()
    {
        using var silo = new TestSilo(
            """{"items":[{"id":"first","name":"Similar Name"},{"id":"exact","name":"NAME"}]}""",
            """{"items":[{"id":"first","name":"Similar Name"},{"id":"second","name":"Other"}]}""");
        Assert.Equal("exact", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
        Assert.Equal("first", await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null) { PersonId = " " }));
        Assert.Equal("Name", silo.Requests[0].Query["q"]);
        Assert.Equal("20", silo.Requests[0].Query["limit"]);
    }

    [Theory]
    [InlineData("{\"items\":[]}")]
    [InlineData("{\"items\":[{\"id\":\"partial\",\"name\":\"Name\"}],\"page\":{\"has_more\":true,\"next_cursor\":\"next\"}}")]
    public async Task UnresolvedAndPartialCastSearchesDoNotNavigate(string response)
    {
        using var silo = new TestSilo(response);
        Assert.Null(await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
    }

    [Fact]
    public async Task FailedCastLookupIsHarmless()
    {
        using var silo = new TestSilo().Enqueue("""{"status":403}""", HttpStatusCode.Forbidden);
        Assert.Null(await silo.Client.Grids.ResolvePersonAsync(new CastMember("Name", null, null)));
    }

    [Fact]
    public async Task CanceledWorksDoesNotSendRequests()
    {
        using var silo = new TestSilo();
        using var cancellation = new CancellationTokenSource();
        cancellation.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => WorksAsync(silo, "p", PersonMediaFilter.All, cancellationToken: cancellation.Token));
        Assert.Empty(silo.Requests);
    }
}

public class PersonPresentationTests
{
    /// <summary>The badges of a person whose page is opened on a day.</summary>
    private static async Task<string[]> MetadataAsync(DateOnly today, string? birth = null, string? death = null, string? birthplace = null)
    {
        using var silo = new TestSilo(JsonSerializer.Serialize(new { id = "p", name = "A Person", birth_date = birth, death_date = death, birthplace }));
        return (await silo.Client.Grids.PersonProfileAsync("p", today)).Metadata;
    }

    [Theory]
    [InlineData(" a person third ", "AP")]
    [InlineData("single", "S")]
    [InlineData("", "")]
    public void PortraitInitialsUseAtMostTwoWords(string name, string initials) =>
        Assert.Equal(initials, RustPersonItems.Initials(name, CultureInfo.InvariantCulture));

    [Fact]
    public async Task LivingMetadataUsesBirthdayAwareAgeAndOfficialBadgeOrder()
    {
        Assert.Equal(["Born Apr 25, 1940", "85 years old", "New York"], await MetadataAsync(new DateOnly(2026, 4, 24), "1940-04-25", birthplace: " New York "));
        Assert.Equal(["Born Apr 25, 1940", "86 years old", "New York"], await MetadataAsync(new DateOnly(2026, 4, 25), "1940-04-25", birthplace: " New York "));
    }

    [Fact]
    public async Task DeceasedMetadataUsesAgeAtDeathInsteadOfCurrentAge()
    {
        var today = new DateOnly(2026, 10, 31);
        Assert.Equal(["Born Apr 25, 1940", "Died Mar 24, 2020 (age 79)"], await MetadataAsync(today, "1940-04-25", "2020-03-24"));
        Assert.Equal(["Died Mar 24, 2020"], await MetadataAsync(today, death: "2020-03-24"));
        Assert.Empty(await MetadataAsync(today));
    }

    [Fact]
    public async Task FutureBirthDoesNotProduceNegativeAge() =>
        Assert.Equal(["Born Jan 1, 2030"], await MetadataAsync(new DateOnly(2026, 10, 31), "2030-01-01"));

    [Theory]
    [InlineData(null, null)]
    [InlineData(" \n ", null)]
    [InlineData(" A biography. ", "A biography.")]
    [InlineData("A biography...", "A biography.")]
    [InlineData("A biography…", "A biography.")]
    [InlineData("A biography. … \u2028...", "A biography.")]
    [InlineData("A biography?…", "A biography?")]
    [InlineData("...", null)]
    [InlineData("Biography.\n\nDescription above from the Wikipedia article, licensed under CC-BY-SA.", "Biography.")]
    public async Task BioCleanupMatchesOfficialAttributionAndTruncationRules(string? input, string? expected)
    {
        using var silo = new TestSilo(JsonSerializer.Serialize(new { bio = input }));
        Assert.Equal(expected, (await silo.Client.Grids.PersonProfileAsync("p", new DateOnly(2026, 10, 31))).Bio);
    }
}

public sealed class PersonWorksTests : IDisposable
{
    private readonly TestGridPages _pages = new();

    public void Dispose() => _pages.Dispose();

    /// <param name="total">0: the server knows none.</param>
    private Task<GridPageResult> PageAsync(bool more, long total, params string[] titles) =>
        _pages.PageAsync(titles, more ? "next" : null, total, totalExact: total > 0);

    [Fact]
    public async Task PagingDeduplicatesWithoutReplacingExistingCardsAndPreservesKnownTotal()
    {
        using var state = new PersonWorks();
        using var one = await PageAsync(true, 100, "1", "2");
        Assert.True(state.Apply(state.Begin(PersonMediaFilter.All, showAudiobooks: true), one));
        Assert.Equal("100 titles", state.CountLabel);
        // Marks the card, so that another one of the same title would show.
        state.SetFlags(new("2", InWatchlist: true, Favorite: false, Played: false, ClearProgress: false));
        var more = state.BeginMore()!;
        Assert.Null(state.BeginMore());
        using var two = await PageAsync(false, 100, "2", "3");
        Assert.True(state.Apply(more, two));
        Assert.Equal(["1", "2", "3"], state.Cards.Ids());
        Assert.True(state.Cards!.Card(1)!.InWatchlist);
        Assert.False(state.HasMore);
        Assert.False(state.IsLoading);
        Assert.True(state.HasLoaded);
        Assert.Null(state.BeginMore());
    }

    [Fact]
    public async Task FilterGenerationRejectsLatePagesAndFailures()
    {
        using var state = new PersonWorks();
        var old = state.Begin(PersonMediaFilter.Movies, showAudiobooks: true);
        var current = state.Begin(PersonMediaFilter.Series, showAudiobooks: true);
        using var late = await PageAsync(false, 1, "old");
        Assert.False(state.Apply(old, late));
        Assert.False(state.Fail(old));
        Assert.True(state.IsLoading);
        using var page = await PageAsync(false, 1, "current");
        Assert.True(state.Apply(current, page));
        Assert.Equal(PersonMediaFilter.Series, state.Filter);
        Assert.Equal(["current"], state.Cards.Ids());
        Assert.Equal("1 title", state.CountLabel);
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task ChangingTheFilterClearsTheTitlesAtOnce()
    {
        using var state = new PersonWorks();
        using var one = await PageAsync(true, 100, "1");
        state.Apply(state.Begin(PersonMediaFilter.All, showAudiobooks: true), one);
        state.Begin(PersonMediaFilter.Movies, showAudiobooks: true);
        Assert.Null(state.Cards);
        Assert.Equal((0, 0L, false, true), (state.Count, state.Total, state.HasLoaded, state.IsLoading));
        Assert.Null(state.CountLabel);
    }

    [Fact]
    public async Task FirstPageFailureRemainsRetryableInsteadOfAppearingAsEmptyFilmography()
    {
        using var state = new PersonWorks();
        Assert.True(state.Fail(state.Begin(PersonMediaFilter.All, showAudiobooks: true)));
        Assert.False(state.HasLoaded);
        Assert.False(state.IsLoading);
        Assert.Equal("Couldn't load works. Try again.", state.Error);
        Assert.Null(state.CountLabel);
        Assert.Null(state.BeginMore());
        using var none = await PageAsync(false, 0);
        Assert.True(state.Apply(state.Begin(state.Filter, showAudiobooks: true), none));
        Assert.True(state.HasLoaded);
        Assert.Null(state.Error);
    }

    [Fact]
    public async Task AppendFailureLatchesAutomaticPagingAndManualRetryKeepsCardsAndCursor()
    {
        using var state = new PersonWorks();
        using var one = await PageAsync(true, 0, "1");
        state.Apply(state.Begin(PersonMediaFilter.All, showAudiobooks: true), one);
        Assert.Equal("1+ titles", state.CountLabel);
        var more = state.BeginMore()!;
        Assert.True(state.Fail(more));
        Assert.Null(state.BeginMore());
        var retry = state.BeginMore(retry: true)!;
        Assert.True(retry.Read.Append);
        Assert.True(JsonElement.DeepEquals(more.Read.After!.Next, retry.Read.After!.Next));
        Assert.Null(state.Error);
        Assert.Equal(["1"], state.Cards.Ids());
        using var two = await PageAsync(false, 0, "2");
        state.Apply(retry, two);
        Assert.Equal("2 titles", state.CountLabel);
    }

    [Fact]
    public async Task NoGrowthPageCannotTriggerAnAutomaticPagingLoop()
    {
        using var state = new PersonWorks();
        using var one = await PageAsync(true, 0, "1");
        state.Apply(state.Begin(PersonMediaFilter.All, showAudiobooks: true), one);
        using var same = await PageAsync(true, 0, "1");
        state.Apply(state.BeginMore()!, same);
        Assert.Equal("Couldn't load more works. Try again.", state.Error);
        Assert.Null(state.BeginMore());
        Assert.NotNull(state.BeginMore(retry: true));
    }

    /// <summary>The person's filters arrive when they like, and with them the setting for the next works.</summary>
    [Fact]
    public async Task EveryPageIsAskedForWithTheAudiobookSettingOfTheFirst()
    {
        using var silo = new TestSilo("""{"items":[{"content_id":"1","type":"movie"}],"page":{"has_more":true,"next_cursor":"next"}}""",
            """{"items":[{"content_id":"2","type":"movie"},{"content_id":"a","type":"audiobook"}],"page":{"has_more":false}}""");
        Task<GridPageResult> ReadAsync(PersonWorksRequest request) => silo.Client.Grids.PersonAsync("p", request.Filter.Type,
            request.ShowAudiobooks, ArtworkWidths.Tv1080, request.Read.After, request.Read.Shown);
        using var state = new PersonWorks();
        var first = state.Begin(PersonMediaFilter.All, showAudiobooks: false);
        using var one = await ReadAsync(first);
        state.Apply(first, one);

        var more = state.BeginMore()!;
        using var two = await ReadAsync(more);

        Assert.False(more.ShowAudiobooks);
        Assert.True(state.Apply(more, two));
        Assert.Equal(["1", "2"], state.Cards.Ids());
        Assert.True(state.Begin(PersonMediaFilter.All, showAudiobooks: true).ShowAudiobooks);
    }

    [Fact]
    public async Task LeavingRouteFencesLateTransportAndPreservesAlreadyLoadedCardsForBack()
    {
        using var state = new PersonWorks();
        using var one = await PageAsync(true, 0, "1");
        state.Apply(state.Begin(PersonMediaFilter.All, showAudiobooks: true), one);
        var pending = state.BeginMore()!;
        state.StopLoading();
        Assert.False(state.IsLoading);
        Assert.True(state.HasLoaded);
        Assert.True(state.HasMore);
        using var late = await PageAsync(false, 1, "late");
        Assert.False(state.Apply(pending, late));
        Assert.False(state.Fail(pending));
        Assert.Equal(["1"], state.Cards.Ids());
        Assert.NotNull(state.BeginMore());
    }
}
