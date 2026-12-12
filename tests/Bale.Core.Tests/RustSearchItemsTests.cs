using System.Text.Json;
using Bale.Core.Browse;
using Xunit;

namespace Bale.Core.Tests;

public sealed class RustSearchItemsTests
{
    [Fact]
    public void TheFiltersAreThePillsAndTheCountFollowsTheField()
    {
        SearchMediaFilter[] filters = [SearchMediaFilter.All, SearchMediaFilter.Movies, SearchMediaFilter.Series];
        using var json = JsonDocument.Parse(RustSearchItems.HeaderJson(filters, SearchMediaFilter.Movies, "12 results", 446));
        var root = json.RootElement;
        Assert.Equal("12 results", root.GetProperty("count").GetString());
        Assert.Equal(446, root.GetProperty("field").GetDouble());
        Assert.Equal(JsonValueKind.Null, root.GetProperty("caption").ValueKind);
        Assert.Equal(JsonValueKind.Null, root.GetProperty("letters").ValueKind);
        var pills = root.GetProperty("controls").EnumerateArray().ToList();
        Assert.Equal(["All", "Movies", "Series"], pills.Select(pill => pill.GetProperty("label").GetString()));
        Assert.Equal([false, true, false], pills.Select(pill => pill.GetProperty("active").GetBoolean()));
    }

    [Fact]
    public void NoStatusMeansNoCount()
    {
        using var json = JsonDocument.Parse(RustSearchItems.HeaderJson([SearchMediaFilter.All], SearchMediaFilter.All, "", 400));
        Assert.Equal(JsonValueKind.Null, json.RootElement.GetProperty("count").ValueKind);
    }

    [Fact]
    public void PeopleCarryTheirNameAndPhotoKey()
    {
        SearchPerson[] people = [new("1", "Ann Lee", new Uri("https://example.test/a.jpg")), new("2", "Bo", null)];
        using var json = JsonDocument.Parse(RustSearchItems.PeopleJson(people));
        var list = json.RootElement.EnumerateArray().ToList();
        Assert.Equal("Ann Lee", list[0].GetProperty("name").GetString());
        Assert.Equal("https://example.test/a.jpg", list[0].GetProperty("picture").GetString());
        Assert.Equal(JsonValueKind.Null, list[1].GetProperty("picture").ValueKind);
    }
}
