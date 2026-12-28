using System.Text.Json;

namespace Bale.Core.Detail;

public sealed partial class DetailFeed
{
    /// <summary>
    /// Explicit detail picks persist across devices even without a player (TvItemDetailViewModel.kt).
    /// Auto deletes the series/movie choice. Version/Edition selections never write track preferences.
    /// The writes go one after the other, so rapid picks cannot leave an older choice on the server.
    /// </summary>
    /// <param name="ownerId">The movie or the series.</param>
    /// <param name="body">What the server is sent; null takes the choice back.</param>
    public Task SaveTrackChoiceAsync(string ownerId, PlaybackSelectorKind kind, JsonElement? body, CancellationToken cancellationToken = default) =>
        _native.RunAsync("title.track_choice", cancellationToken, json =>
        {
            json.WriteString("owner_id", ownerId);
            json.WriteString("kind", kind.Word());
            json.WritePropertyName("body");
            if (body is { } choice) choice.WriteTo(json);
            else json.WriteNullValue();
        });
}
