using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Detail;

/// <summary>SeriesAudioChoice.kt / SeriesSubtitleChoice.kt: server choices use catalog signatures, not rendered labels.</summary>
public static partial class PlaybackTrackChoices
{
    public static string OwnerId(ItemDetail detail) => BaleCoreTracks.DetailOwnerId(detail);

    public static AudioPreferenceUpdate Audio(FileVersion version, int ordinal) =>
        BaleCoreTracks.AudioChoice(version, ordinal);

    public static SubtitlePreferenceUpdate Subtitle(FileVersion version, int selectionIndex) =>
        BaleCoreTracks.SubtitleChoice(version, selectionIndex);

    /// <summary>SeriesSubtitleChoice.Off: subtitles off for the series or movie, the web and Apple spelling.</summary>
    public static SubtitlePreferenceUpdate SubtitleOff() => BaleCoreTracks.SubtitleOff();
}

public sealed partial class DetailFeed
{
    private readonly SemaphoreSlim _trackChoiceWrites = new(1, 1);

    /// <summary>
    /// Explicit detail picks persist across devices even without a player (TvItemDetailViewModel.kt).
    /// Auto deletes the series/movie choice. Version/Edition selections never write track preferences.
    /// Serialize writes so rapid picks cannot leave an older choice on the server.
    /// </summary>
    /// <param name="ownerId">The movie or the series.</param>
    /// <param name="body">What the server is sent; null takes the choice back.</param>
    public Task SaveTrackChoiceAsync(string ownerId, PlaybackSelectorKind kind, JsonElement? body, CancellationToken cancellationToken = default) =>
        WriteTrackChoiceAsync(ownerId, kind, body, cancellationToken);

    /// <summary>
    /// A track picked in the player, once a plan plays it (<see cref="PlayerTrackPreferences"/>;
    /// TvPlayerViewModel.kt saveSeriesAudio / saveSeriesSubtitle): the same PUT a Detail pick sends, in the same line, so
    /// neither overtakes the other.
    /// </summary>
    public Task SaveTrackPreferenceAsync(PlayerTrackPreferenceWrite write, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(write);
        var kind = write.Kind == PlayerTrackKind.Audio ? PlaybackSelectorKind.Audio : PlaybackSelectorKind.Subtitles;
        return WriteTrackChoiceAsync(write.OwnerId, kind, write.Body, cancellationToken);
    }

    /// <summary>SeriesTrackChoiceWriter.kt LOAD_FLUSH_TIMEOUT_MS: how long a read waits for the writes on their way.</summary>
    public static TimeSpan TrackChoiceSettleTimeout { get; } = TimeSpan.FromMilliseconds(1500);

    /// <summary>
    /// Waits, at most <paramref name="timeout"/>, for the track preference writes already on their way (tvOS
    /// SiloAPI.watchDetail settlePendingWrites; Android's 1.5 s flush before a load, SeriesTrackChoiceWriter.kt reconcile),
    /// so a detail read or a start after it gets the server's answer to them. A write still out after that is not waited for.
    /// </summary>
    public async Task WhenTrackChoicesSavedAsync(TimeSpan timeout)
    {
        if (await _trackChoiceWrites.WaitAsync(timeout).ConfigureAwait(false)) _trackChoiceWrites.Release();
    }

    /// <summary>One track preference write, in the line every write takes; the detail cache it made stale goes with it.</summary>
    private async Task WriteTrackChoiceAsync(string ownerId, PlaybackSelectorKind kind, JsonElement? body, CancellationToken cancellationToken)
    {
        NoteChange();
        await _trackChoiceWrites.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            await _native.RunAsync("title.track_choice", cancellationToken, json =>
            {
                json.WriteString("owner_id", ownerId);
                json.WriteString("kind", kind.Word());
                json.WritePropertyName("body");
                if (body is { } choice) choice.WriteTo(json);
                else json.WriteNullValue();
            }).ConfigureAwait(false);
        }
        finally
        {
            // Other episode details can contain this series' old effective preference, even after
            // an uncertain write. Do not let the preload cache resurrect it on the next episode.
            ForgetAll();
            NoteChange();
            _trackChoiceWrites.Release();
        }
    }
}
