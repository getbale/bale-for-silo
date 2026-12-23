using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Detail;

/// <summary>What a title's page reads besides its title, as the native pages it takes (<see cref="TitlePage"/>).</summary>
public sealed partial class DetailFeed
{
    internal async Task<BaleCorePage> SeasonsPageAsync(string seriesId, CancellationToken cancellationToken) =>
        (await PageAsync("title.seasons", cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteBoolean("native", true);
        }).ConfigureAwait(false)).Page!;

    internal async Task<BaleCorePage> EpisodesPageAsync(string seriesId, long season, CancellationToken cancellationToken) =>
        (await PageAsync("title.episodes", cancellationToken, json =>
        {
            json.WriteString("series_id", seriesId);
            json.WriteNumber("season", season);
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

    /// <summary>
    /// What a page shows of the viewer's progress, read together after something was watched: the title, the episode Play plays
    /// and the given seasons. The titles go into the cache, unless it was emptied meanwhile: then they may be old already.
    /// </summary>
    /// <param name="series">The series the seasons are of; null for a title without any.</param>
    internal async Task<(ItemDetail[] Titles, BaleCorePage Page)> StateAsync(string id, string? series, string? playing, long[] seasons,
        CancellationToken cancellationToken)
    {
        var forgotten = Volatile.Read(ref _forgotten);
        var (read, state) = await _native.CallForPageAsync("title.state", BaleCoreApiJson.Default.TitleStateAnswer, cancellationToken, json =>
        {
            json.WriteString("id", id);
            json.WriteString("series", series);
            json.WriteString("playing", playing);
            json.WriteStartArray("seasons");
            foreach (var season in seasons) json.WriteNumberValue(season);
            json.WriteEndArray();
            json.WriteNumber("backdrop_width", _backdropWidth);
        }).ConfigureAwait(false);
        var title = read.Title with { Files = new TitleFiles(state!.StateTitle()) };
        ItemDetail[] titles = read.Playing is { } episode ? [title, episode with { Files = new TitleFiles(state.StatePlaying()) }] : [title];
        lock (_cacheLock)
        {
            if (_forgotten == forgotten)
                foreach (var detail in titles) Remember(detail.ContentId, Task.FromResult(detail));
        }
        return (titles, state);
    }

    private Task<(JsonElement Result, BaleCorePage? Page)> PageAsync(string call, CancellationToken cancellationToken,
        Action<Utf8JsonWriter> arguments) => _native.CallForPageAsync(call, BaleCoreApiJson.Default.JsonElement, cancellationToken, arguments);
}
