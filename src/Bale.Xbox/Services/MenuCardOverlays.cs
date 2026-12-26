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

    /// <summary>Counts the changes: cards drawn at another version have other badges.</summary>
    internal static int Version { get; private set; }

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
            Version++;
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
            if (!changed) return;
            Version++;
            RustGridPage.TellLook();
        }
        catch (Exception ex)
        {
            if (!IsCurrent()) return;
            Log.Error("Read card overlays", ex);
            if (_current is null)
            {
                _current = CardOverlayPreferences.Default;
                Version++;
                RustGridPage.TellLook();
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

#if DEBUG_SERVER
    /// <summary>Debug `overlays`: the card-overlays source and the badge metrics at poster and wide card widths.</summary>
    internal static string Describe()
    {
        var prefs = Current;
        if (prefs is null) return "overlays source=pending\n";
        var output = $"overlays source={prefs.Source} enabled={prefs.Enabled} preset={prefs.Preset.ToString().ToLowerInvariant()}\n"
            + $"document={prefs.SourceDocument ?? "null"}\n";
        var poster = LayoutV2.Tokens.Poster.Width;
        var raster = Windows.UI.Xaml.Window.Current.Content?.XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p;
        return output + Sizes("poster", poster, false) + Sizes("wide", LayoutV2.Tokens.Wide.Width, true);

        string Sizes(string shape, double width, bool wide)
        {
            var m = CardOverlayMetrics.Measure(prefs.Preset, prefs.Style, width, wide, poster, raster);
            return string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{shape} width={width:0.##} scale={m.Scale:0.####} font={m.FontSize:0.##} weight={m.Weight} tracking={m.Tracking / 1000d:0.###} line={m.FontSize:0.##} height={m.Height:0.##} pad={m.PaddingInline:0.##}x{m.PaddingBlock:0.##} border={m.Border:0.##} gap={m.StackGap:0.##} inset={m.EdgeInset:0.##} radius={m.Radius:0.##}\n");
        }
    }
#endif
}
