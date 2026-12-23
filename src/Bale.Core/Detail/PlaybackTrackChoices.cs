using Bale.Core.Api.Models;
using Bale.Core.Native;
using Bale.Core.Playback;
using Microsoft.Kiota.Abstractions.Serialization;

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
        IParsable? choice = trackIndex is not { } index ? null
            : kind == PlaybackSelectorKind.Audio ? PlaybackTrackChoices.Audio(version, index) : PlaybackTrackChoices.Subtitle(version, index);
        await WriteTrackChoiceAsync(PlaybackTrackChoices.OwnerId(detail), kind, choice, cancellationToken).ConfigureAwait(false);
    }

    /// <summary>
    /// A track picked in the player, once a plan plays it (<see cref="PlayerTrackPreferences"/>;
    /// TvPlayerViewModel.kt saveSeriesAudio / saveSeriesSubtitle): the same PUT a Detail pick sends, in the same line, so
    /// neither overtakes the other.
    /// </summary>
    public Task SaveTrackPreferenceAsync(PlayerTrackPreferenceWrite write, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(write);
        if (write.Audio is { } audio) return WriteTrackChoiceAsync(write.OwnerId, PlaybackSelectorKind.Audio, audio, cancellationToken);
        if (write.Subtitle is not { } subtitle) throw new ArgumentException("The write has no body.", nameof(write));
        return WriteTrackChoiceAsync(write.OwnerId, PlaybackSelectorKind.Subtitles, subtitle, cancellationToken);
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
    /// <param name="choice">Null takes the choice back.</param>
    private async Task WriteTrackChoiceAsync(string ownerId, PlaybackSelectorKind kind, IParsable? choice, CancellationToken cancellationToken)
    {
        NoteChange();
        await _trackChoiceWrites.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            await _native.RunAsync("title.track_choice", cancellationToken, json =>
            {
                json.WriteString("owner_id", ownerId);
                json.WriteString("kind", kind == PlaybackSelectorKind.Audio ? "audio" : "subtitles");
                json.Server("body", choice);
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
