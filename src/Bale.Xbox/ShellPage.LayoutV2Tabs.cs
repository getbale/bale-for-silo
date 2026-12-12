using System.Runtime.CompilerServices;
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
    private readonly ConditionalWeakTable<ToggleButton, TabChrome> _tabChrome = new();
    private readonly UISettings _topBarSettings = new();
    private readonly AccessibilitySettings _topBarAccessibility = new();
    private readonly SolidColorBrush _topBarMark = new();

    private void ConfigureTopBar()
    {
        var tokens = LayoutV2.Tokens;
        TopBar.Margin = new Thickness(tokens.ContentLeft, tokens.SafeTop,
            tokens.Platform.Width - tokens.ContentRight, 0);
        TopBar.Height = tokens.TopBarHeight;
        AvatarButton.Width = AvatarButton.Height = tokens.TopBarHeight;
        AvatarInitial.FontFamily = LayoutV2.Inter;
        AvatarInitial.FontSize = tokens.Body.Size;
        ArtworkTextShadow.Attach(AvatarInitial);
        TopBarChrome.ConfigureWordmark(Wordmark, WordmarkShadow);
        Root.LostFocus += (_, _) => UpdateTopBarFocus();
#if DEBUG_SERVER
        // The Rust bar (rust-shell) opens once TopBar and its host are laid out.
        TopBar.SizeChanged += (_, _) => SyncRustBar();
#endif
        Tabs.LayoutUpdated += (_, _) => RepositionTopBarMenu();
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
        _topBarMark.Color = _topBarAccessibility.HighContrast
            ? _topBarSettings.UIElementColor(UIElementType.WindowText)
            : LayoutV2.FromArgb(ProfileAccent.Mark);
    }

    private void OnTabPanelLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is StackPanel panel) panel.Spacing = LayoutV2.Tokens.GapSmall;
    }

    private void OnTabLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is not ToggleButton { DataContext: TabView item } tab) return;
        if (!_tabChrome.TryGetValue(tab, out var chrome) || !ReferenceEquals(chrome.Item, item))
        {
            _tabChrome.Remove(tab);
            chrome = new TabChrome(tab, item, _topBarMark);
            _tabChrome.Add(tab, chrome);
        }

        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        chrome.Update(ResolveTopBarTab(item, focused), animate: false);
    }

    private TopBarTabState ResolveTopBarTab(TabView item, DependencyObject? focused)
    {
        // TB-7 uses logical menu state. An exiting panel may still be visible during its own fade.
        bool inBar = IsWithin(focused, TopBar);
        var focusedTab = inBar && focused is Control { DataContext: TabView view } ? view.Destination : (TopBarTab?)null;
#if DEBUG_SERVER
        if (ShellBarFocus() is { } shell) (inBar, focusedTab) = shell;
#endif
        bool barFocused = inBar || _libraryMenu.IsOpen || _forYouMenu.IsOpen
            || ProfilePanel.Visibility == Visibility.Visible;
        return TopBarTabState.Resolve(item.Destination, CurrentTab?.Destination, focusedTab, barFocused);
    }

    private void UpdateTopBarFocus()
    {
        UpdateTopBarAccent();
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        bool animate = _topBarSettings.AnimationsEnabled;
        foreach (var item in _tabs)
        {
            if (ButtonFor(item) is { } tab && _tabChrome.TryGetValue(tab, out var chrome))
                chrome.Update(ResolveTopBarTab(item, focused), animate);
        }
#if DEBUG_SERVER
        SyncRustBar();
        SyncRustMenu();
        QueueRustPieces();
#endif
    }

    private sealed class TabChrome(ToggleButton tab, TabView item, Brush mark)
        : TopBarChrome(tab, item.Title, IconPath(item.Destination), mark)
    {
        public TabView Item { get; } = item;

        private static string IconPath(TopBarTab destination) => destination switch
        {
            TopBarTab.Search => LucidePaths.Search,
            TopBarTab.Home => LucidePaths.House,
            TopBarTab.Movies => LucidePaths.Film,
            TopBarTab.Series => LucidePaths.Tv,
            TopBarTab.Music => LucidePaths.Music,
            TopBarTab.Audiobooks => LucidePaths.BookHeadphones,
            TopBarTab.Mixed => LucidePaths.Layers,
            TopBarTab.ForYou => LucidePaths.Sparkles,
            TopBarTab.Calendar => LucidePaths.Calendar,
            _ => throw new ArgumentOutOfRangeException(nameof(destination)),
        };
    }
}
