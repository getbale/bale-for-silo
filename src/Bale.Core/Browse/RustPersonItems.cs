using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.People;
using Bale.Core.Text;

namespace Bale.Core.Browse;

/// <summary>
/// The JSON of bale_ui.dll's person page (native/bale-ui-ffi, `bale_ui_grid_set_person` and `bale_ui_grid_set_header`;
/// debug switch rust-person): what PersonPage's info box and filter pills show (ui-pages.md B.2 item 7).
/// </summary>
public static class RustPersonItems
{
    /// <summary>"In Your Library": the heading on the first-row line, the page's title.</summary>
    public const string Heading = "In Your Library";

    /// <summary>
    /// `{"name", "initials", "photo", "birth", "bio", "details"}`; no profile yet: empty fields (the skeleton). The photo
    /// key is its URL, so the host maps it straight back to what it downloads.
    /// </summary>
    public static string PersonJson(PersonProfile? person, IReadOnlyDictionary<PersonMediaFilter, long> counts, DateOnly today,
        CultureInfo? culture = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("name", person?.Name ?? string.Empty);
            json.WriteString("initials", person is null ? string.Empty : Initials(person.Name, culture ?? CultureInfo.CurrentCulture));
            if (person?.PhotoUrl is { } photo) json.WriteString("photo", photo.ToString());
            else json.WriteNull("photo");
            json.WriteString("birth", person is null ? string.Empty : string.Join(" · ", person.Metadata(today)));
            json.WriteString("bio", person?.Bio ?? string.Empty);
            json.WriteString("details", person is null ? string.Empty : Details(counts));
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>PersonPage.ShowLayoutV2Profile: the first text element of the first two words, upper case.</summary>
    public static string Initials(string name, CultureInfo culture) =>
        string.Concat(name.Split(' ', StringSplitOptions.RemoveEmptyEntries).Take(2)
            .Select(word => StringInfo.GetNextTextElement(word).ToUpper(culture)));

    /// <summary>PersonPage.ShowKnownWorkCounts: "12 titles in your library" once All's count is known, else empty.</summary>
    public static string Details(IReadOnlyDictionary<PersonMediaFilter, long> counts) =>
        counts.TryGetValue(PersonMediaFilter.All, out var total) ? CountFormat.Noun(total, "title", "titles") + " in your library"
            : string.Empty;

    /// <summary>PersonFilterView.Label: "Movies 12" once the count is known.</summary>
    public static string FilterLabel(PersonMediaFilter filter, IReadOnlyDictionary<PersonMediaFilter, long> counts) =>
        counts.TryGetValue(filter, out var count) ? $"{filter.Label} {CountFormat.Grouped(count)}" : filter.Label;

    /// <summary>The filter pills as the grid's header controls: no count or caption, the selected filter active.</summary>
    public static string HeaderJson(IReadOnlyList<PersonMediaFilter> filters, PersonMediaFilter selected,
        IReadOnlyDictionary<PersonMediaFilter, long> counts)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteNull("count");
            json.WriteNull("caption");
            json.WriteStartArray("controls");
            foreach (var filter in filters)
            {
                var label = FilterLabel(filter, counts);
                json.WriteStartObject();
                json.WriteString("label", label);
                json.WriteNull("detail");
                json.WriteNull("glyph");
                json.WriteNull("badge");
                json.WriteBoolean("active", filter == selected);
                json.WriteString("name", label);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
