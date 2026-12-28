using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Settings;

public enum EpisodeImagePreference
{
    Unknown,
    Unsupported,
    Show,
    HideUnwatched,
}

/// <summary>What is known of the two settings a wide card follows, before they are read.</summary>
/// <param name="Generation">The profile they are of.</param>
/// <param name="TitleArt">Null while it was never read.</param>
public sealed record KnownArtwork(int Generation, bool? TitleArt, EpisodeImagePreference EpisodeImages);

/// <summary>
/// The two settings that decide what a wide card shows, which Rust reads together (artwork_settings.rs). One that can't
/// be read keeps this session's last answer. The app's own are native/bale-core/src/known_artwork.rs's.
/// </summary>
public sealed partial class PlaybackSettingsFeed
{
    private bool? _titleArt;
    private EpisodeImagePreference _episodeImages;
    /// <summary>The read under way for the profile of the moment: both settings are usually wanted at once.</summary>
    private Task<(bool TitleArt, EpisodeImagePreference EpisodeImages)>? _artworkRead;

    /// <summary>The server-resolved title art preference (TitleArtPreferences.swift); on until the server says otherwise.</summary>
    public async Task<bool> RefreshTitleArtAsync() => (await RefreshArtworkAsync().ConfigureAwait(false)).TitleArt;

    /// <summary>The profile's spoiler preference for the stills of unwatched episodes (Android EpisodeSpoilers.kt).</summary>
    public async Task<EpisodeImagePreference> RefreshEpisodeImagesAsync() =>
        (await RefreshArtworkAsync().ConfigureAwait(false)).EpisodeImages;

    private Task<(bool TitleArt, EpisodeImagePreference EpisodeImages)> RefreshArtworkAsync()
    {
        lock (_sync)
        {
            if (_artworkRead is { IsCompleted: false } read) return read;
            var generation = _generation;
            return _artworkRead = Task.Run(() => ReadArtworkAsync(generation));
        }
    }

    private async Task<(bool TitleArt, EpisodeImagePreference EpisodeImages)> ReadArtworkAsync(int generation)
    {
        ArtworkSettings? read = null;
        try
        {
            read = await Native.CallAsync("settings.artwork", BaleCoreApiJson.Default.ArtworkSettings).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or JsonException or BaleCoreException)
        {
        }

        return KeepArtwork(generation, read);
    }

    /// <summary>
    /// The last known values, for a call that reads the settings itself: what it read goes to
    /// <see cref="KeepArtwork(int, ArtworkSettings?)"/> with the same generation.
    /// </summary>
    public KnownArtwork KnownArtwork()
    {
        lock (_sync)
        {
            return new(_generation, _titleArt, _episodeImages);
        }
    }

    /// <summary>Remembers what was read for the profile of <paramref name="generation"/> and answers the values that count now.</summary>
    internal (bool TitleArt, EpisodeImagePreference EpisodeImages) KeepArtwork(int generation, ArtworkSettings? read)
    {
        lock (_sync)
        {
            // Another profile acts now: its own read answers for it.
            if (generation != _generation) return (true, EpisodeImagePreference.Unknown);

            if (read?.TitleArt is { } titleArt)
            {
                _titleArt = titleArt;
            }

            var images = read?.EpisodeImages switch
            {
                "unsupported" => EpisodeImagePreference.Unsupported,
                "show" => EpisodeImagePreference.Show,
                "hide_unwatched" => EpisodeImagePreference.HideUnwatched,
                _ => EpisodeImagePreference.Unknown,
            };
            if (images != EpisodeImagePreference.Unknown)
            {
                _episodeImages = images;
            }
            return (_titleArt ?? true, _episodeImages);
        }
    }
}
