using System.Text.Json;
using Bale.Core.Browse;

namespace Bale.Core.Tests;

/// <summary>Pages of a grid for the tests of what holds them, made by Rust from a server's answers.</summary>
internal sealed class TestGridPages : IDisposable
{
    private readonly TestSilo _silo = new();

    /// <summary>The first page of a query with these titles, which the caller disposes.</summary>
    /// <param name="next">The cursor of the page after it; null at the end.</param>
    /// <param name="total">Of the whole query; null: the server doesn't say.</param>
    public Task<GridPageResult> PageAsync(string[] titles, string? next = null, long? total = null, bool totalExact = false)
    {
        _silo.Enqueue(JsonSerializer.Serialize(new
        {
            items = titles.Select(title => new { content_id = title, type = "movie", title }),
            total,
            total_exact = totalExact,
            page = new { has_more = next is not null, next_cursor = next },
        }));
        return _silo.Client.Grids.SearchAsync("x", null, showAudiobooks: true, ArtworkWidths.Tv1080);
    }

    /// <summary>A library's Collections list with these shelves, which the caller disposes; the ids are the titles too.</summary>
    public Task<GridPageResult> CollectionsAsync(params (string? Shelf, string[] Collections)[] shelves)
    {
        _silo.Enqueue(JsonSerializer.Serialize(new
        {
            groups = shelves.Select((shelf, order) => new
            {
                name = shelf.Shelf, sort_order = order, collections = shelf.Collections.Select(id => new { id, title = id }),
            }),
        }));
        return _silo.Client.Grids.CollectionsAsync("7");
    }

    public void Dispose() => _silo.Dispose();
}
