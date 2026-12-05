using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Settings;

public enum EpisodeImagePreference
{
    Unknown,
    Unsupported,
    Show,
    HideUnwatched,
}

public sealed partial class PlaybackSettingsFeed
{
    internal const string HideEpisodeImagesKey = "catalog.hide_unwatched_episode_images";
    private readonly SemaphoreSlim _episodeImageRefresh = new(1);
    private EpisodeImagePreference _episodeImages;

    /// <summary>Read the signed-in profile's Calendar spoiler preference. A transient failure keeps its last answer.</summary>
    public async Task<EpisodeImagePreference> RefreshEpisodeImagesAsync()
    {
        var generation = Generation();
        await _episodeImageRefresh.WaitAsync().ConfigureAwait(false);
        try
        {
            var memoryKey = MemoryKey("episode_images");
            lock (_sync)
            {
                if (generation != _generation) return EpisodeImagePreference.Unknown;
                if (_episodeImages == EpisodeImagePreference.Unknown && memoryKey is not null)
                {
                    _episodeImages = Memory?.Read(memoryKey) switch
                    {
                        "hide" => EpisodeImagePreference.HideUnwatched,
                        "show" => EpisodeImagePreference.Show,
                        "unsupported" => EpisodeImagePreference.Unsupported,
                        _ => EpisodeImagePreference.Unknown,
                    };
                }
            }

            var preference = await ReadEpisodeImagesAsync(generation).ConfigureAwait(false);
            lock (_sync)
            {
                if (generation != _generation) return EpisodeImagePreference.Unknown;
                if (preference == EpisodeImagePreference.Unknown) return _episodeImages;

                _episodeImages = preference;
                if (memoryKey is not null)
                {
                    try
                    {
                        Memory?.Write(memoryKey, preference switch
                        {
                            EpisodeImagePreference.HideUnwatched => "hide",
                            EpisodeImagePreference.Show => "show",
                            _ => "unsupported",
                        });
                    }
                    catch (Exception) { /* A failed write keeps the session value. */ }
                }
                return preference;
            }
        }
        finally
        {
            _episodeImageRefresh.Release();
        }
    }

    private async Task<EpisodeImagePreference> ReadEpisodeImagesAsync(int generation)
    {
        try
        {
            // Android EpisodeSpoilers.kt gates the effective read on all three capability fields.
            var contract = await api.Api.V2.Settings.Contract.Capabilities.GetAsync().ConfigureAwait(false);
            if (contract is null || generation != Generation()) return EpisodeImagePreference.Unknown;
            if (contract is not { ApiVersion: 1, ManifestRevision: >= 17, SupportsBatchedEffective: true })
                return EpisodeImagePreference.Unsupported;

            var effective = await api.Api.V2.Settings.Values.Effective.GetAsync(
                c => c.QueryParameters.Keys = [HideEpisodeImagesKey]).ConfigureAwait(false);
            if (effective is null) return EpisodeImagePreference.Unknown;
            var value = effective.Items?.FirstOrDefault(item => item.Key == HideEpisodeImagesKey)?.Value;
            // Android EpisodeSpoilerStore.kt enables protection only for a JSON boolean true.
            return value is UntypedBoolean enabled && enabled.GetValue()
                ? EpisodeImagePreference.HideUnwatched : EpisodeImagePreference.Show;
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            return EpisodeImagePreference.Unsupported;
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or FormatException or System.Text.Json.JsonException)
        {
            return EpisodeImagePreference.Unknown;
        }
    }
}
