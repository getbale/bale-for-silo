using Bale.Core.Connection;
using Bale.Core.Layout;
using Windows.Storage;

namespace Bale.Xbox.Services;

internal static class ProfileAccent
{
    private static readonly Dictionary<string, string?> ServerColors = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, uint> Marks = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, uint> TextColors = new(StringComparer.Ordinal);
    private static readonly Dictionary<string, uint> Backdrops = new(StringComparer.Ordinal);

    /// <summary>The viewer picked another accent.</summary>
    internal static event Action? Changed;

    private static string? PreferenceKey => AppSettings.ProfileScope(Session.Client?.ProfileId) is { } scope
        ? "AccentOverride." + scope : null;

    internal static string? Override => PreferenceKey is { } key
        ? ApplicationData.Current.LocalSettings.Values[key] as string : null;

    internal static string Effective => SettingsAccent.Resolve(Override, ServerColor);

    /// <summary>The server's own accent, or Bale's default when it has none: what "Server" shows.</summary>
    internal static string Server => SettingsAccent.Resolve(null, ServerColor);

    private static string? ServerColor
    {
        get
        {
            if (Session.Client is not { } client) return null;
            var server = ServerAddress.ToBaseUrl(client.Server);
            if (!ServerColors.TryGetValue(server, out var serverColor))
            {
                serverColor = AppSettings.GetServerBranding(client.Server).AccentColor;
                ServerColors.Add(server, serverColor);
            }
            return serverColor;
        }
    }

    internal static uint Mark => Derive(Marks, AccentMark.FromServerColor);
    internal static uint Text => Derive(TextColors, AccentMark.TextFromServerColor);
    internal static uint Backdrop => Derive(Backdrops, AccentMark.BackdropFromServerColor);

    private static uint Derive(Dictionary<string, uint> cache, Func<string, uint> derive)
    {
        var accent = Effective;
        if (!cache.TryGetValue(accent, out uint color)) cache.Add(accent, color = derive(accent));
        return color;
    }

    internal static void Save(string? value)
    {
        if (PreferenceKey is not { } key) return;
        var values = ApplicationData.Current.LocalSettings.Values;
        if (SettingsAccent.Normalize(value) is { } accent) values[key] = accent;
        else values.Remove(key);
        Changed?.Invoke();
    }
}
