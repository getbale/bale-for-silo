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
        // The Rust bar opens once TopBar and its host are laid out.
        TopBar.SizeChanged += (_, _) => SyncRustBar();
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
        // The Rust bar draws the tabs: the hidden XAML tabs get their chrome only in the fallback (FailRustBar).
        if (RustShellOn || sender is not ToggleButton { DataContext: TabView item } tab) return;
        var chrome = ChromeFor(tab, item);
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var (state, cursor) = ResolveTopBarTab(item, focused);
        chrome.Update(state, animate: false, cursor);
    }

    private TabChrome ChromeFor(ToggleButton tab, TabView item)
    {
        if (!_tabChrome.TryGetValue(tab, out var chrome) || !ReferenceEquals(chrome.Item, item))
        {
            _tabChrome.Remove(tab);
            chrome = new TabChrome(tab, item, _topBarMark);
            _tabChrome.Add(tab, chrome);
        }
        return chrome;
    }

    /// <summary>The tab's state, and whether it shows the focus outline. TB-8 (owner 12-14): the tab whose menu is open
    /// stays expanded while focus is in that menu, without the outline.</summary>
    private (TopBarTabState State, bool Cursor) ResolveTopBarTab(TabView item, DependencyObject? focused)
    {
        // TB-7 uses logical menu state. An exiting panel may still be visible during its own fade.
        bool inBar = IsWithin(focused, TopBar);
        var focusedTab = inBar && focused is Control { DataContext: TabView view } ? view.Destination : (TopBarTab?)null;
#if DEBUG_SERVER
        if (ShellBarFocus() is { } shell) (inBar, focusedTab) = shell;
#endif
        bool barFocused = inBar || _libraryMenu.IsOpen || _forYouMenu.IsOpen
            || ProfilePanel.Visibility == Visibility.Visible;
        var menuTab = (_libraryMenu.IsOpen || _forYouMenu.IsOpen) && _panelTab is Control { DataContext: TabView open }
            ? open.Destination : (TopBarTab?)null;
        var state = TopBarTabState.Resolve(item.Destination, CurrentTab?.Destination, focusedTab ?? menuTab, barFocused);
        return (state, focusedTab == item.Destination);
    }

    private void UpdateTopBarFocus()
    {
        UpdateTopBarAccent();
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        bool animate = _topBarSettings.AnimationsEnabled;
        // The XAML tabs' chrome (TopBarChrome) is made and kept up only in the Rust bar's fallback; step 4b-2 deletes it.
        if (!RustShellOn)
        {
            foreach (var item in _tabs)
            {
                if (ButtonFor(item) is { } tab)
                {
                    var (state, cursor) = ResolveTopBarTab(item, focused);
                    ChromeFor(tab, item).Update(state, animate, cursor);
                }
            }
        }
        SyncRustBar();
        SyncRustMenu();
        QueueRustPieces();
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
