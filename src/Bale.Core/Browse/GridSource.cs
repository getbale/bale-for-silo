using System.Buffers;
using System.Text;
using System.Text.Json;

namespace Bale.Core.Browse;

/// <summary>
/// What a grid page shows, as the page's own code names it (native/bale-app/src/grid_page/source.rs). Two that show the same
/// are equal.
/// </summary>
/// <param name="Json">The source's object.</param>
public sealed record GridSource(string Json)
{
    /// <summary>The titles watched, the last one first.</summary>
    public static GridSource History() => Of("history", _ => { });

    /// <param name="list">"watchlist" or "favorites".</param>
    /// <param name="inline">On For You, where Favorites shows films or series.</param>
    /// <param name="fallback">Shown because there are no recommendations yet.</param>
    public static GridSource Personal(string list, bool inline = false, bool fallback = false) => Of("personal", json =>
    {
        json.WriteString("list", list);
        json.WriteBoolean("inline", inline);
        json.WriteBoolean("fallback", fallback);
    });

    /// <summary>A row's Explore all.</summary>
    /// <param name="libraryId">The library page the row is on; null on Home.</param>
    /// <param name="opensIn">The library its titles open in.</param>
    public static GridSource Section(string sectionId, string title, string? libraryId, string? mediaScope, string? opensIn) => Of("section", json =>
    {
        json.WriteString("section_id", sectionId);
        json.WriteString("title", title);
        json.WriteString("library_id", libraryId);
        json.WriteString("media_scope", mediaScope);
        json.WriteString("opens_in", opensIn);
    });

    /// <summary>A library's Browse.</summary>
    public static GridSource Library(string libraryId, string title, string? mediaType) => Of("library", json =>
    {
        json.WriteString("library_id", libraryId);
        json.WriteString("title", title);
        json.WriteString("media_type", mediaType);
    });

    /// <summary>A library's Collections.</summary>
    public static GridSource Collections(string libraryId, string title, string? mediaScope) => Of("collections", json =>
    {
        json.WriteString("library_id", libraryId);
        json.WriteString("title", title);
        json.WriteString("media_scope", mediaScope);
    });

    /// <summary>What a collection's card opens.</summary>
    /// <param name="libraryId">The library page it is on; null: the collection's own library.</param>
    /// <param name="libraryType">The type of its library, on a title's page; null when the server doesn't say it.</param>
    public static GridSource Collection(CollectionTarget target, string title, string? libraryId = null, string? mediaScope = null,
        string? libraryType = null) => Of("collection", json =>
    {
        json.WriteString("id", target.Id);
        json.WriteString("title", title);
        json.WriteBoolean("user_collection", target.UserCollection);
        json.WriteString("library_id", libraryId ?? target.LibraryId);
        json.WriteString("media_scope", mediaScope);
        json.WriteString("library_type", libraryType);
    });

    private static GridSource Of(string kind, Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            json.WriteString("kind", kind);
            write(json);
            json.WriteEndObject();
        }
        return new GridSource(Encoding.UTF8.GetString(buffer.WrittenSpan));
    }
}
