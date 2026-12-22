using System.Text.Json;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Settings;

public enum EpisodeImagePreference
{
    Unknown,
    Unsupported,
    Show,
    HideUnwatched,
}

/// <summary>
/// The two settings that decide what a wide card shows, which Rust reads together (artwork_settings.rs). One that can't
/// be read keeps its last answer: this session's, else the one remembered on this device.
/// </summary>
public sealed partial class PlaybackSettingsFeed
{
    private bool? _titleArt;
    private EpisodeImagePreference _episodeImages;
    /// <summary>The read under way for the profile of the moment: both settings are usually wanted at once.</summary>
    private Task<(bool TitleArt, EpisodeImagePreference EpisodeImages)>? _artworkRead;

    internal BaleCoreApi? Native { get; init; }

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
            if (Native is { } native)
                read = await native.CallAsync("settings.artwork", BaleCoreApiJson.Default.ArtworkSettings).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or JsonException or BaleCoreException)
        {
        }

        lock (_sync)
        {
            // Another profile acts now: its own read answers for it.
            if (generation != _generation) return (true, EpisodeImagePreference.Unknown);

            if (read?.TitleArt is { } titleArt)
            {
                if (_titleArt != titleArt) RememberArtwork("title_art", titleArt.ToString());
                _titleArt = titleArt;
            }
            else if (_titleArt is null && bool.TryParse(RecallArtwork("title_art"), out var remembered))
            {
                _titleArt = remembered;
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
                if (_episodeImages != images)
                    RememberArtwork("episode_images", images switch
                    {
                        EpisodeImagePreference.HideUnwatched => "hide",
                        EpisodeImagePreference.Show => "show",
                        _ => "unsupported",
                    });
                _episodeImages = images;
            }
            else if (_episodeImages == EpisodeImagePreference.Unknown)
            {
                _episodeImages = RecallArtwork("episode_images") switch
                {
                    "hide" => EpisodeImagePreference.HideUnwatched,
                    "show" => EpisodeImagePreference.Show,
                    "unsupported" => EpisodeImagePreference.Unsupported,
                    _ => EpisodeImagePreference.Unknown,
                };
            }

            return (_titleArt ?? true, _episodeImages);
        }
    }

    private string? RecallArtwork(string setting) => MemoryKey(setting) is { } key ? Memory?.Read(key) : null;

    private void RememberArtwork(string setting, string value)
    {
        if (MemoryKey(setting) is not { } key) return;
        try { Memory?.Write(key, value); }
        catch (Exception) { /* A failed write keeps the session value. */ }
    }
}
