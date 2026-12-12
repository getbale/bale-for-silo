using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.People;
using Xunit;

namespace Bale.Core.Tests;

public sealed class RustPersonItemsTests
{
    private static readonly DateOnly Today = new(2026, 12, 11);

    [Fact]
    public void TheInfoBoxCarriesWhatPersonPageShows()
    {
        var person = new PersonProfile("p", "Ann Marie Lee", new Uri("https://example.test/p.jpg"), "A bio.",
            new DateOnly(1980, 1, 2), null, "Springfield");
        var counts = new Dictionary<PersonMediaFilter, long> { [PersonMediaFilter.All] = 12 };
        using var json = JsonDocument.Parse(RustPersonItems.PersonJson(person, counts, Today, CultureInfo.InvariantCulture));
        var root = json.RootElement;
        Assert.Equal("Ann Marie Lee", root.GetProperty("name").GetString());
        Assert.Equal("AM", root.GetProperty("initials").GetString());
        Assert.Equal("https://example.test/p.jpg", root.GetProperty("photo").GetString());
        Assert.Equal(string.Join(" · ", person.Metadata(Today)), root.GetProperty("birth").GetString());
        Assert.Equal("A bio.", root.GetProperty("bio").GetString());
        Assert.Equal("12 titles in your library", root.GetProperty("details").GetString());
    }

    [Fact]
    public void BeforeTheProfileEveryFieldIsEmptyAndUnknownCountsShowNothing()
    {
        using var json = JsonDocument.Parse(RustPersonItems.PersonJson(null, new Dictionary<PersonMediaFilter, long>(), Today));
        Assert.Equal(string.Empty, json.RootElement.GetProperty("name").GetString());
        Assert.Equal(JsonValueKind.Null, json.RootElement.GetProperty("photo").ValueKind);
        var person = new PersonProfile("p", "Cher", null, null, null, null, null);
        using var noBio = JsonDocument.Parse(RustPersonItems.PersonJson(person, new Dictionary<PersonMediaFilter, long>(), Today));
        Assert.Equal(string.Empty, noBio.RootElement.GetProperty("bio").GetString());
        Assert.Equal(string.Empty, noBio.RootElement.GetProperty("details").GetString());
        Assert.Equal("C", noBio.RootElement.GetProperty("initials").GetString());
    }

    [Fact]
    public void TheFiltersArePillsWithTheirKnownCountsAndTheSelectedOneActive()
    {
        var counts = new Dictionary<PersonMediaFilter, long> { [PersonMediaFilter.All] = 1200, [PersonMediaFilter.Movies] = 7 };
        using var json = JsonDocument.Parse(RustPersonItems.HeaderJson(
            [PersonMediaFilter.All, PersonMediaFilter.Movies, PersonMediaFilter.Series], PersonMediaFilter.Movies, counts));
        var controls = json.RootElement.GetProperty("controls");
        Assert.Equal(3, controls.GetArrayLength());
        Assert.Equal(RustPersonItems.FilterLabel(PersonMediaFilter.All, counts), controls[0].GetProperty("label").GetString());
        Assert.StartsWith("All ", controls[0].GetProperty("label").GetString());
        Assert.Equal("Movies 7", controls[1].GetProperty("label").GetString());
        Assert.Equal("Series", controls[2].GetProperty("label").GetString());
        Assert.Equal([false, true, false], controls.EnumerateArray().Select(c => c.GetProperty("active").GetBoolean()));
        Assert.Equal(JsonValueKind.Null, json.RootElement.GetProperty("count").ValueKind);
    }
}
