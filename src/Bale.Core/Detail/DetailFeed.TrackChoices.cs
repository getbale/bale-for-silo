using System.Text.Json;
using Bale.Core.Playback;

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
        WriteTrackChoiceAsync(ownerId, kind, body, cancellationToken);

    /// <summary>
    /// A track picked in the player, once a plan plays it (<see cref="PlaybackAttempt.TakePlayedTracks"/>;
    /// TvPlayerViewModel.kt saveSeriesAudio / saveSeriesSubtitle): the same PUT a Detail pick sends, in the same line, so
    /// neither overtakes the other.
    /// </summary>
    public Task SaveTrackPreferenceAsync(PlayerTrackPreferenceWrite write, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(write);
        var kind = write.Kind == PlayerTrackKind.Audio ? PlaybackSelectorKind.Audio : PlaybackSelectorKind.Subtitles;
        return WriteTrackChoiceAsync(write.OwnerId, kind, write.Body, cancellationToken);
    }

    /// <summary>One track preference write. Rust sends them in the order they were started here, one after the other.</summary>
    private Task WriteTrackChoiceAsync(string ownerId, PlaybackSelectorKind kind, JsonElement? body, CancellationToken cancellationToken) =>
        _native.RunAsync("title.track_choice", cancellationToken, json =>
        {
            json.WriteString("owner_id", ownerId);
            json.WriteString("kind", kind.Word());
            json.WritePropertyName("body");
            if (body is { } choice) choice.WriteTo(json);
            else json.WriteNullValue();
        });
}
