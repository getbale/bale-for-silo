using System.Text.Json;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>The title page's events, from the file native/bale-ui-ffi/src/detail_json.rs writes them against.</summary>
public class RustDetailSubjectTests
{
    private static RustDetailSubject Read(string name)
    {
        using var events = JsonDocument.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "DialogData", "detail-events.json")));
        return RustDetailSubject.Read(events.RootElement.GetProperty(name).GetRawText());
    }

    [Fact]
    public void A_card_has_its_row_its_id_and_its_place() =>
        Assert.Equal(new RustDetailSubject("Episode 7", Row: "episodes", Item: "e7", Column: 6, Slot: 1), Read("card"));

    [Fact]
    public void The_details_facts_are_a_card_without_an_id() =>
        Assert.Equal(new RustDetailSubject("Details", Column: 0, Slot: 0), Read("facts"));

    [Fact]
    public void Everything_else_says_what_it_is()
    {
        Assert.Equal(new RustDetailSubject("Resume", Action: "play"), Read("action"));
        Assert.Equal(new RustDetailSubject("Season 3, 8 episodes", Tab: 3), Read("tab"));
        Assert.Equal(new RustDetailSubject("A text.", Synopsis: true), Read("synopsis"));
        Assert.Equal(new RustDetailSubject("Retry"), Read("button"));
    }
}
