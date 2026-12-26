using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>Where a grid goes on. It belongs to the query and the artwork widths of the page it came with.</summary>
public sealed class GridContinuation
{
    internal GridContinuation(JsonElement next) => Next = next;

    /// <summary>Rust's own; handed back unchanged.</summary>
    internal JsonElement Next { get; }
}

/// <summary>One page of a grid, which whoever read it disposes.</summary>
/// <param name="Cards">Null when <paramref name="Unchanged"/>.</param>
/// <param name="Next">Null at the end.</param>
/// <param name="Total">Of the whole query; null for a library that doesn't say.</param>
/// <param name="Digest">What the page was built from; sent back with the next read of the same page.</param>
/// <param name="Unchanged">The page of the digest that was sent is still what the server says.</param>
public sealed record GridPageResult(GridCards? Cards, GridContinuation? Next, long? Total, bool TotalExact,
    string Digest, bool Unchanged) : IDisposable
{
    public void Dispose() => Cards?.Dispose();
}

/// <summary>
/// The cards of Search, of the Person page and of a library's Collections list, read and built by Rust (native/bale-core/src/grid_calls.rs).
/// Every method takes the continuation of the page before (null for the first page) and the digest of the page on screen.
/// Failures are the exceptions of <see cref="BaleCoreApi"/>, and an <see cref="InvalidDataException"/> for a continuation of
/// the server that leads nowhere.
/// </summary>
public sealed partial class GridFeed
{
    private readonly BaleCoreApi _native;

    internal GridFeed(BaleCoreApi native) => _native = native;

    /// <summary>The titles of a search, forty a page.</summary>
    /// <param name="type">"movie", "series" or "audiobook"; null for all.</param>
    public Task<GridPageResult> SearchAsync(string query, string? type, bool showAudiobooks, ArtworkWidths widths, GridContinuation? after = null,
        string? shown = null, CancellationToken cancellationToken = default) => PageAsync(json =>
        {
            json.WriteString("kind", "search");
            json.WriteString("query", query);
            json.WriteString("type", type);
            json.WriteBoolean("show_audiobooks", showAudiobooks);
        }, widths, after, shown, cancellationToken);

    /// <summary>A person's titles, sixty a page.</summary>
    public Task<GridPageResult> PersonAsync(string personId, string? type, bool showAudiobooks, ArtworkWidths widths,
        GridContinuation? after = null, string? shown = null, CancellationToken cancellationToken = default) => PageAsync(json =>
        {
            json.WriteString("kind", "person");
            json.WriteString("person_id", personId);
            json.WriteString("type", type);
            json.WriteBoolean("show_audiobooks", showAudiobooks);
        }, widths, after, shown, cancellationToken);

    /// <summary>A library's Collections list, whole: a row per shelf in the server's order. <see cref="PageCard.Collection"/> is what a card opens.</summary>
    public Task<GridPageResult> CollectionsAsync(string libraryId, string? shown = null, CancellationToken cancellationToken = default) =>
        ReadAsync("library.collections", json =>
        {
            json.WriteString("library_id", libraryId);
            json.WriteString("shown", shown);
        }, cancellationToken);

    private Task<GridPageResult> PageAsync(Action<Utf8JsonWriter> source, ArtworkWidths widths, GridContinuation? after, string? shown,
        CancellationToken cancellationToken) => ReadAsync("grid.page", json =>
        {
            widths.Write(json);
            json.WriteStartObject("source");
            source(json);
            json.WriteEndObject();
            json.WritePropertyName("after");
            if (after is null) json.WriteNullValue();
            else after.Next.WriteTo(json);
            json.WriteString("shown", shown);
        }, cancellationToken);

    private async Task<GridPageResult> ReadAsync(string call, Action<Utf8JsonWriter> arguments, CancellationToken cancellationToken)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var (answer, page) = await _native.CallForPageAsync(call, BaleCoreApiJson.Default.GridAnswer, cancellationToken, arguments)
            .ConfigureAwait(false);
        return new GridPageResult(page is null ? null : new GridCards(page), answer.Next is { } next ? new GridContinuation(next) : null,
            answer.Total, answer.TotalExact, answer.Digest, answer.Unchanged);
    }
}
