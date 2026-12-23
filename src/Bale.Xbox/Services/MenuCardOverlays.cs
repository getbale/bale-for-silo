using Bale.Core;
using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>The acting viewer's overlay preferences, shared by the realized card layers.</summary>
internal static class MenuCardOverlays
{
    private static SiloClient? _client;
    private static string? _profile;
    private static bool _loading;
    private static DateTimeOffset _expires;

    internal static CardOverlayPreferences? Current =>
        ReferenceEquals(_client, Session.Client) && _profile == _client?.ProfileId ? _current : null;

    private static CardOverlayPreferences? _current;
    internal static event Action? Changed;

    /// <summary>Counts the changes: cards drawn at another version have other badges.</summary>
    internal static int Version { get; private set; }

    private static void NoteChange()
    {
        Version++;
        Changed?.Invoke();
    }

    internal static async Task RefreshAsync()
    {
        var client = Session.Client;
        var profile = client?.ProfileId;
        if (!ReferenceEquals(_client, client) || _profile != profile)
        {
            _client = client;
            _profile = profile;
            _current = null;
            _loading = false;
            _expires = default;
            NoteChange();
        }
        if (client is null || _loading || DateTimeOffset.UtcNow < _expires) return;

        _loading = true;
        bool IsCurrent() => ReferenceEquals(client, _client) && ReferenceEquals(client, Session.Client)
            && profile == _profile && profile == client.ProfileId;
        try
        {
            var preferences = await client.ReadCardOverlaysAsync();
            if (!IsCurrent()) return;
            var changed = _current is null || _current.Source != preferences.Source || _current.Enabled != preferences.Enabled
                || _current.SourceDocument != preferences.SourceDocument
                || !_current.Images.SequenceEqual(preferences.Images);
            _current = preferences;
            if (changed) NoteChange();
        }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Read card overlays", ex);
            if (_current is null)
            {
                _current = CardOverlayPreferences.Default;
                NoteChange();
            }
        }
        finally
        {
            if (IsCurrent())
            {
                _expires = DateTimeOffset.UtcNow.AddMinutes(1);
                _loading = false;
            }
        }
    }
}
