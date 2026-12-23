using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Detail;

/// <summary>SeriesAudioChoice.kt / SeriesSubtitleChoice.kt: server choices use catalog signatures, not rendered labels.</summary>
public static partial class PlaybackTrackChoices
{
    /// <summary>What the title page says when the server refused a choice.</summary>
    public const string SaveFailedMessage = "Couldn't save that playback choice. Try again.";

    /// <summary>What it says when the choice landed and reading the title's tracks again failed.</summary>
    public const string RefreshFailedMessage = "Saved, but couldn't refresh playback choices. Try again.";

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
    public async Task SaveTrackChoiceAsync(ItemDetail detail, FileVersion version, PlaybackSelectorKind kind,
        int? trackIndex, CancellationToken cancellationToken = default)
    {
        if (kind is not (PlaybackSelectorKind.Audio or PlaybackSelectorKind.Subtitles) || detail.Type is not ("movie" or "episode")) return;
        var ownerId = PlaybackTrackChoices.OwnerId(detail);
        await WriteTrackChoiceAsync(async token =>
        {
            if (kind == PlaybackSelectorKind.Audio)
            {
                if (trackIndex is { } ordinal)
                    await _api.Api.V2.AudioPrefs[ownerId].PutAsync(PlaybackTrackChoices.Audio(version, ordinal), cancellationToken: token).ConfigureAwait(false);
                else
                    await _api.Api.V2.AudioPrefs[ownerId].DeleteAsync(cancellationToken: token).ConfigureAwait(false);
            }
            else
            {
                if (trackIndex is { } index)
                    await _api.Api.V2.SubtitlePrefs[ownerId].PutAsync(PlaybackTrackChoices.Subtitle(version, index), cancellationToken: token).ConfigureAwait(false);
                else
                    await _api.Api.V2.SubtitlePrefs[ownerId].DeleteAsync(cancellationToken: token).ConfigureAwait(false);
            }
        }, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// A track picked in the player, once a plan plays it (<see cref="PlayerTrackPreferences"/>;
    /// TvPlayerViewModel.kt saveSeriesAudio / saveSeriesSubtitle): the same PUT a Detail pick sends, in the same line, so
    /// neither overtakes the other.
    /// </summary>
    public Task SaveTrackPreferenceAsync(PlayerTrackPreferenceWrite write, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(write);
        if (write.Audio is { } audio)
            return WriteTrackChoiceAsync(token => _api.Api.V2.AudioPrefs[write.OwnerId].PutAsync(audio, cancellationToken: token), cancellationToken);
        if (write.Subtitle is not { } subtitle) throw new ArgumentException("The write has no body.", nameof(write));
        return WriteTrackChoiceAsync(token => _api.Api.V2.SubtitlePrefs[write.OwnerId].PutAsync(subtitle, cancellationToken: token), cancellationToken);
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
    private async Task WriteTrackChoiceAsync(Func<CancellationToken, Task> write, CancellationToken cancellationToken)
    {
        await _trackChoiceWrites.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            await write(cancellationToken).ConfigureAwait(false);
        }
        finally
        {
            // Other episode details can contain this series' old effective preference, even after
            // an uncertain write. Do not let the preload cache resurrect it on the next episode.
            ForgetAll();
            _trackChoiceWrites.Release();
        }
    }
}
