using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>A title page's collections row, as bale-cli lists it.</summary>
/// <param name="Title">The collection's name, or "Also in".</param>
/// <param name="IsPreview">The cards are one collection's other titles, which Explore all follows; else each is a collection.</param>
public sealed record TitleCollectionsRow(string Title, bool IsPreview, IReadOnlyList<PageCard> Cards);

/// <summary>
/// What a title's page reads besides its title, as the native pages it takes (<see cref="TitlePage"/>). Each <c>library</c> is
/// the one the page was opened from (<see cref="GetAsync"/>).
/// </summary>
public sealed partial class DetailFeed
{
    internal async Task<BaleCorePage> SeasonsPageAsync(string seriesId, string? library, CancellationToken cancellationToken) =>
        (await PageAsync("title.seasons", cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteString("library_id", library);
            json.WriteBoolean("native", true);
        }).ConfigureAwait(false)).Page!;

    /// <param name="seasonId">The season's own id, by which the server lists its upcoming and missing episodes; null without them.</param>
    internal async Task<BaleCorePage> EpisodesPageAsync(string seriesId, long season, string? seasonId, string? library,
        CancellationToken cancellationToken) =>
        (await PageAsync("title.episodes", cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteString("library_id", library);
            json.WriteNumber("season", season);
            json.WriteString("season_id", seasonId);
            json.WriteBoolean("native", true);
        }).ConfigureAwait(false)).Page!;

    internal async Task<BaleCorePage> SimilarPageAsync(string id, CancellationToken cancellationToken) =>
        (await PageAsync("title.similar", cancellationToken, json => json.WriteString("id", id)).ConfigureAwait(false)).Page!;

    /// <summary>What the row says besides its cards; without a page there is no row to show.</summary>
    internal Task<(JsonElement Row, BaleCorePage? Page)> CollectionsPageAsync(string id, string type, CancellationToken cancellationToken) =>
        PageAsync("title.collections", cancellationToken, json =>
        {
            json.WriteString("id", id);
            json.WriteString("type", type);
        });

    /// <summary>The same row, for the console tool; null when a title has none.</summary>
    public async Task<TitleCollectionsRow?> CollectionsRowAsync(string id, string type, CancellationToken cancellationToken = default)
    {
        var (row, page) = await CollectionsPageAsync(id, type, cancellationToken).ConfigureAwait(false);
        using (page)
        {
            if (page is null) return null;
            var cards = Enumerable.Range(0, page.Rows()[0].Cards).Select(column => page.Card(0, column)!).ToArray();
            return new(row.GetProperty("title").GetString()!, row.GetProperty("collection").ValueKind != JsonValueKind.Null, cards);
        }
    }

    /// <summary>
    /// What a page shows of the viewer's progress, read together after something was watched: the title, the episode Play plays
    /// and the given seasons. Rust keeps the titles, as those of <see cref="GetAsync"/>.
    /// </summary>
    /// <param name="series">The series the seasons are of; null for a title without any.</param>
    internal async Task<BaleCorePage> StateAsync(string id, string? series, string? playing, long[] seasons, string? library,
        CancellationToken cancellationToken) =>
        (await PageAsync("title.state", cancellationToken, json =>
        {
            json.WriteString("id", id);
            json.WriteString("series", series);
            json.WriteString("playing", playing);
            json.WriteStartArray("seasons");
            foreach (var season in seasons) json.WriteNumberValue(season);
            json.WriteEndArray();
            json.WriteString("library_id", library);
            json.WriteNumber("backdrop_width", _backdropWidth);
        }).ConfigureAwait(false)).Page!;

    private Task<(JsonElement Result, BaleCorePage? Page)> PageAsync(string call, CancellationToken cancellationToken,
        Action<Utf8JsonWriter> arguments) => _native.CallForPageAsync(call, BaleCoreApiJson.Default.JsonElement, cancellationToken, arguments);
}
