using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Settings;

public sealed partial class PlaybackSettingsFeed
{
    internal const string TitleArtKey = "ui.title_art";
    private readonly SemaphoreSlim _titleArtRefresh = new(1);
    private bool? _titleArt;

    /// <summary>Read the server-resolved title art preference, preserving the last answer on transient failures.</summary>
    public async Task<bool> RefreshTitleArtAsync()
    {
        var generation = Generation();
        await _titleArtRefresh.WaitAsync().ConfigureAwait(false);
        try
        {
            var memoryKey = MemoryKey("title_art");
            lock (_sync)
            {
                if (generation != _generation) return true;
                if (_titleArt is null && memoryKey is not null)
                    _titleArt = bool.TryParse(Memory?.Read(memoryKey), out var remembered) ? remembered : null;
            }

            var enabled = await ReadTitleArtAsync(generation).ConfigureAwait(false);
            lock (_sync)
            {
                if (generation != _generation) return true;
                if (enabled is not { } value) return _titleArt ?? true;

                _titleArt = value;
                if (memoryKey is not null)
                {
                    try { Memory?.Write(memoryKey, value.ToString()); }
                    catch (Exception) { /* A failed write keeps the session value. */ }
                }
                return value;
            }
        }
        finally
        {
            _titleArtRefresh.Release();
        }
    }

    private async Task<bool?> ReadTitleArtAsync(int generation)
    {
        try
        {
            // TitleArtPreferences.swift lets the effective endpoint resolve profile, device and default.
            var contract = await api.Api.V2.Settings.Contract.Capabilities.GetAsync().ConfigureAwait(false);
            if (contract is null || generation != Generation()) return null;
            if (contract is not { ApiVersion: 1, ManifestRevision: >= 16, SupportsBatchedEffective: true })
                return true;

            var effective = await api.Api.V2.Settings.Values.Effective.GetAsync(
                c => c.QueryParameters.Keys = [TitleArtKey]).ConfigureAwait(false);
            if (effective is null) return null;
            var value = effective.Items?.FirstOrDefault(item => item.Key == TitleArtKey)?.Value;
            return value is not UntypedBoolean enabled || enabled.GetValue();
        }
        catch (ApiException ex) when (ex.ResponseStatusCode == 404)
        {
            return true;
        }
        catch (Exception ex) when (ex is ApiException or HttpRequestException or OperationCanceledException
            or InvalidOperationException or FormatException or System.Text.Json.JsonException)
        {
            return null;
        }
    }
}
