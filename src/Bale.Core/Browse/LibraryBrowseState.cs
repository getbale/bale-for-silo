using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

public sealed record LibraryBrowseRequest(int Generation, LibraryBrowseQuery Query, LibraryBrowseContinuation? Continuation, bool Append);

/// <summary>Only the newest filter generation may publish. Appending preserves existing card identities.</summary>
public sealed class LibraryBrowseState
{
    // Ids, generation and paging flags live in Rust (catalog_browse.rs LibraryBrowse); the cards,
    // query, continuation and error text stay here, shown while Rust's flags say so.
    private readonly LibraryBrowseHandle _handle = BaleCoreCatalogBrowse.CreateLibrary();
    private readonly List<MediaCard> _items = [];
    private NativeLibraryBrowseSnapshot _state;
    private LibraryBrowseQuery? _query;
    private LibraryBrowseContinuation? _continuation;
    private string? _error;

    public int Generation => _state.Generation;
    public LibraryBrowseQuery? Query => _state.HasQuery != 0 ? _query : null;
    public IReadOnlyList<MediaCard> Items => _items;
    public LibraryBrowseContinuation? Continuation => _state.HasContinuation != 0 ? _continuation : null;
    public bool HasMore => _state.HasContinuation != 0;
    public bool IsLoading => _state.IsLoading != 0;
    public bool IsLoadingMore => _state.IsLoadingMore != 0;
    public string? Error => _state.Error != 0 ? _error : null;
    public bool? LibraryHasItems => _state.LibraryHasItems switch { 0 => null, 1 => false, _ => true };

    public unsafe LibraryBrowseRequest Begin(LibraryBrowseQuery query)
    {
        fixed (NativeLibraryBrowseSnapshot* state = &_state) BaleCoreCatalogBrowse.bale_core_library_browse_begin(_handle, state);
        _query = query;
        _items.Clear();
        _continuation = null;
        _error = null;
        return new LibraryBrowseRequest(_state.Generation, query, null, false);
    }

    public unsafe LibraryBrowseRequest? BeginMore()
    {
        byte ok;
        fixed (NativeLibraryBrowseSnapshot* state = &_state) ok = BaleCoreCatalogBrowse.bale_core_library_browse_begin_more(_handle, state);
        return ok != 0 ? new LibraryBrowseRequest(_state.Generation, _query!, _continuation, true) : null;
    }

    public unsafe bool Apply(LibraryBrowseRequest request, LibraryBrowseResult result)
    {
        var cards = result.Cards;
        var ids = new string[cards.Count];
        for (var i = 0; i < ids.Length; i++) ids[i] = cards[i].ContentId;
        var (units, lengths) = BaleCoreCatalogBrowse.Pack(ids);
        var added = new byte[ids.Length];
        byte hasItems = result.LibraryHasItems switch { null => 0, false => 1, true => 2 };
        byte accepted;
        fixed (char* unitPointer = units)
        fixed (uint* lengthPointer = lengths)
        fixed (byte* addedPointer = added)
        fixed (NativeLibraryBrowseSnapshot* state = &_state)
        {
            accepted = BaleCoreCatalogBrowse.bale_core_library_browse_apply(_handle, request.Generation, Convert.ToByte(request.Append),
                (ushort*)unitPointer, (nuint)units.Length, lengthPointer, (nuint)ids.Length,
                Convert.ToByte(result.Continuation is not null), hasItems, addedPointer, state);
        }
        if (accepted == 0) return false;
        for (var i = 0; i < added.Length; i++)
        {
            if (added[i] != 0) _items.Add(cards[i]);
        }
        _continuation = result.Continuation;
        return true;
    }

    public unsafe bool Fail(LibraryBrowseRequest request, Exception error)
    {
        byte accepted;
        fixed (NativeLibraryBrowseSnapshot* state = &_state)
        {
            accepted = BaleCoreCatalogBrowse.bale_core_library_browse_fail(_handle, request.Generation, state);
        }
        if (accepted == 0) return false;
        _error = error.Message;
        return true;
    }

    public unsafe void UpdateCard(MediaCard card)
    {
        int index;
        fixed (char* id = card.ContentId)
        {
            index = BaleCoreCatalogBrowse.bale_core_library_browse_index_of(_handle, (ushort*)id, (nuint)card.ContentId.Length);
        }
        if (index >= 0 && index < _items.Count) _items[index] = card;
    }
}

/// <summary>BrowsePrefsStore: preserve defaults ON; prefix is per-visit and must never be persisted.</summary>
public static class LibraryBrowsePreferences
{
    // Explicit JSON avoids runtime reflection under Native AOT and gives cursors a canonical query key.
    public static string Serialize(LibraryBrowseFilter filter)
    {
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream))
        {
            writer.WriteStartObject();
            writer.WriteString("sort", filter.Sort.Field);
            writer.WriteBoolean("descending", filter.Descending);
            writer.WriteBoolean("matchAll", filter.Facets.MatchAll);
            writer.WriteStartObject("facets");
            foreach (var pair in filter.Facets.Values.OrderBy(pair => pair.Key))
            {
                if (pair.Value.Count == 0) continue;
                writer.WriteStartArray(pair.Key.ToString());
                foreach (var value in pair.Value.Order(StringComparer.Ordinal)) writer.WriteStringValue(value);
                writer.WriteEndArray();
            }

            writer.WriteEndObject();
            writer.WriteEndObject();
        }

        return Encoding.UTF8.GetString(stream.ToArray());
    }

    public static LibraryBrowseFilter? Deserialize(string? json, string? mediaType)
    {
        if (string.IsNullOrWhiteSpace(json)) return null;
        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;
            var field = root.GetProperty("sort").GetString();
            // a60dac2d0 "keep a restored phone sort the library doesn't list": a known field stays in use
            // (and listed); only a field this client doesn't know falls back to Date Added.
            var sort = LibrarySortOption.FromWire(field, mediaType) ?? LibrarySortOption.DateAdded;
            var selection = new LibraryFacetSelection { MatchAll = root.GetProperty("matchAll").GetBoolean() };
            var available = LibraryFacets.For(mediaType);
            foreach (var property in root.GetProperty("facets").EnumerateObject())
            {
                if (!Enum.TryParse<LibraryFacet>(property.Name, out var facet) || !available.Contains(facet)) continue;
                foreach (var value in property.Value.EnumerateArray())
                {
                    if (value.GetString() is { Length: > 0 } text && !selection.Selected(facet).Contains(text)) selection = selection.Toggle(facet, text);
                }
            }

            return new LibraryBrowseFilter { Sort = sort, Descending = root.GetProperty("descending").GetBoolean(), Facets = selection };
        }
        catch (Exception error) when (error is JsonException or InvalidOperationException or KeyNotFoundException)
        {
            return null;
        }
    }
}
