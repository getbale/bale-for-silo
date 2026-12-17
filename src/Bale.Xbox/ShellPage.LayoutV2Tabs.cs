using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    private static readonly HashSet<string> WarmedServerAccents = new(StringComparer.Ordinal);
    private readonly UISettings _topBarSettings = new();
    private readonly AccessibilitySettings _topBarAccessibility = new();
    /// <summary>The current tab's mark: the profile's accent, or the system's text colour in high contrast.</summary>
    private Windows.UI.Color _topBarMark;

    private void ConfigureTopBar()
    {
        var tokens = LayoutV2.Tokens;
        TopBar.Margin = new Thickness(tokens.ContentLeft, tokens.SafeTop,
            tokens.Platform.Width - tokens.ContentRight, 0);
        TopBar.Height = tokens.TopBarHeight;
        Root.LostFocus += (_, _) => UpdateTopBarFocus();
        // The Rust bar opens once TopBar and its host are laid out.
        TopBar.SizeChanged += (_, _) => SyncRustBar();
    }

    private void CacheTopBarAccent()
    {
        if (Session.Client is { } client)
        {
            string server = ServerAddress.ToBaseUrl(client.Server);
            if (!AppSettings.HasCachedServerAccent(server) && WarmedServerAccents.Add(server))
                _ = WarmServerAccentAsync(client.Server, server);
        }
        UpdateTopBarAccent();
    }

    // Older saved sessions have never cached this branding field. Prime it for the next launch
    // without holding up Home or changing the colors of the current process.
    private static async Task WarmServerAccentAsync(Uri uri, string server)
    {
        try
        {
            if (await ServerBranding.FetchAsync(uri) is { } branding && !AppSettings.HasCachedServerAccent(server))
                AppSettings.CacheServerAccent(server, branding.AccentColor);
        }
        catch (Exception ex)
        {
            Log.Error("Cache server accent", ex);
        }
    }

    private void UpdateTopBarAccent()
    {
        _topBarMark = _topBarAccessibility.HighContrast
            ? _topBarSettings.UIElementColor(UIElementType.WindowText)
            : LayoutV2.FromArgb(ProfileAccent.Mark);
    }

    /// <summary>The tab's state, and whether it shows the focus outline. TB-8 (owner 12-14): the tab whose menu is open
    /// stays expanded while focus is in that menu, without the outline.</summary>
    private (TopBarTabState State, bool Cursor) ResolveTopBarTab(TabView item)
    {
        // TB-7 uses logical menu state: the shell model's focus (on the bar, which tab) and the open menus.
        var (inBar, focusedTab) = ShellBarFocus() ?? (false, null);
        bool barFocused = inBar || _libraryMenuOpen || _forYouMenuOpen || _profileMenuOpen;
        var menuTab = (_libraryMenuOpen || _forYouMenuOpen) && _panelTab is { } open ? open.Destination : (TopBarTab?)null;
        var state = TopBarTabState.Resolve(item.Destination, CurrentTab?.Destination, focusedTab ?? menuTab, barFocused);
        return (state, focusedTab == item.Destination);
    }

    private void UpdateTopBarFocus()
    {
        UpdateTopBarAccent();
        SyncRustBar();
        SyncRustMenu();
        QueueRustPieces();
    }
}
