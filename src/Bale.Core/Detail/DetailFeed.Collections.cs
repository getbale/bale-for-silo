using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>A title page's collections row, as the tests read it.</summary>
/// <param name="Title">The collection's name, or "Also in".</param>
/// <param name="IsPreview">The cards are one collection's other titles, which Explore all follows; else each is a collection.</param>
public sealed record TitleCollectionsRow(string Title, bool IsPreview, IReadOnlyList<PageCard> Cards);

public sealed partial class DetailFeed
{
    /// <summary>The collections row of a title's page, for the console tool; null when a title has none.</summary>
    public async Task<TitleCollectionsRow?> CollectionsRowAsync(string id, string type, CancellationToken cancellationToken = default)
    {
        var (row, page) = await _native.CallForPageAsync("title.collections", BaleCoreApiJson.Default.JsonElement, cancellationToken, json =>
        {
            json.WriteString("id", id);
            json.WriteString("type", type);
        }).ConfigureAwait(false);
        using (page)
        {
            if (page is null) return null;
            var cards = Enumerable.Range(0, page.Rows()[0].Cards).Select(column => page.Card(0, column)!).ToArray();
            return new(row.GetProperty("title").GetString()!, row.GetProperty("collection").ValueKind != JsonValueKind.Null, cards);
        }
    }
}
