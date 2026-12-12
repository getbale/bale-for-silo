using System.Text;
using System.Text.Json;

namespace Bale.Core.Browse;

/// <summary>
/// The JSON of bale_ui.dll's Search page (native/bale-ui-ffi, `bale_ui_grid_set_header` with its `field` and
/// `bale_ui_grid_set_people`; debug switch rust-search): SearchPage's filters, result count and People rail
/// (ui-pages.md B.2 item 5). The results are the grid's items (<see cref="RustGridItems"/>).
/// </summary>
public static class RustSearchItems
{
    /// <summary>
    /// The search line: the filters as the header's pills (the selected one active), the count after the host's field
    /// (<paramref name="field"/> epx wide: the text box and, while it shows, its Clear button), no caption.
    /// </summary>
    public static string HeaderJson(IReadOnlyList<SearchMediaFilter> filters, SearchMediaFilter selected, string? count,
        double field)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            if (string.IsNullOrEmpty(count)) json.WriteNull("count");
            else json.WriteString("count", count);
            json.WriteNull("caption");
            json.WriteStartArray("controls");
            foreach (var filter in filters)
            {
                json.WriteStartObject();
                json.WriteString("label", filter.Label);
                json.WriteNull("detail");
                json.WriteNull("glyph");
                json.WriteNull("badge");
                json.WriteBoolean("active", filter == selected);
                json.WriteString("name", filter.Label);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteNull("letters");
            json.WriteNumber("field", field);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>`[{"name", "picture"}]`: the photo's key is its URL, so the host maps it straight back to its download.</summary>
    public static string PeopleJson(IReadOnlyList<SearchPerson> people)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartArray();
            foreach (var person in people)
            {
                json.WriteStartObject();
                json.WriteString("name", person.Name);
                if (person.PhotoUrl is { } photo) json.WriteString("picture", photo.ToString());
                else json.WriteNull("picture");
                json.WriteEndObject();
            }
            json.WriteEndArray();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
