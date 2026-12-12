using System.Runtime.CompilerServices;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>TB-9. Pushed pages put the wordmark and Back at the root bar's content edges.</summary>
public sealed partial class BackBar : UserControl
{
    private static readonly ConditionalWeakTable<Page, BackBar> Installed = new();
    private readonly TopBarChrome _chrome;
    private readonly UISettings _settings = new();
    private Frame? _frame;
    private Page? _page;
    private WeakReference<Control>? _departure;

    public BackBar()
    {
        InitializeComponent();
        var tokens = LayoutV2.Tokens;
        VerticalAlignment = VerticalAlignment.Top;
        Margin = new Thickness(tokens.ContentLeft, tokens.SafeTop, tokens.Platform.Width - tokens.ContentRight, 0);
        Height = tokens.TopBarHeight;
        TopBarChrome.ConfigureWordmark(Wordmark, WordmarkShadow);
        _chrome = new TopBarChrome(BackButton, "Back", LucidePaths.Undo2);
        Update(focused: false, animate: false);
    }

    internal static void Install(Frame frame, object content)
    {
        // Inline catalog and collection pages live in the shell's frame, beneath its own top bar.
        if (content is not (DetailPage or PersonPage or CatalogGridPage
            or RequestDetailPage or SettingsPage or HomeSectionsPage or ServerListPage
#if DEBUG_SERVER
            or RustGridPage or RustDetailPage or RustPersonPage
#endif
            )
            || content is not Page { Content: Grid root } page || Installed.TryGetValue(page, out _)) return;

        var bar = new BackBar { _frame = frame };
        Grid.SetRowSpan(bar, Math.Max(1, root.RowDefinitions.Count));
        // Page dialogs and popovers retain their z-order above the bar.
        var index = page switch
        {
            SettingsPage => 2, // Above the accent gradient and the page frame.
            DetailPage => root.Children.ToList().FindIndex(child => child is DetailActionPopover),
            PersonPage or ServerListPage => root.Children.ToList().FindIndex(child => child is SkylineModalDialog),
#if DEBUG_SERVER
            RustPersonPage => root.Children.ToList().FindIndex(child => child is SkylineModalDialog),
#endif
            _ => root.Children.Count,
        };
        root.Children.Insert(index < 0 ? root.Children.Count : index, bar);
        Installed.Add(page, bar);
    }

    /// <summary>Sign-in (ui-pages.md B.2 item 9) owns its bar: a tagline, and Back only where it stays inside the app.</summary>
    internal void Attach(Page page, string tagline)
    {
        _page = page;
        Installed.Add(page, this);
        var tokens = LayoutV2.Tokens;
        Lead.Spacing = tokens.GapSmall;
        Tagline.Text = tagline;
        Tagline.FontFamily = LayoutV2.Inter;
        Tagline.FontSize = tokens.Body.Size;
        Tagline.Foreground = LayoutV2.CaptionColor;
        Tagline.Visibility = Visibility.Visible;
    }

    internal bool ShowBack { set => BackButton.Visibility = value ? Visibility.Visible : Visibility.Collapsed; }

    internal static bool FocusFrom(DependencyObject source)
    {
        for (var node = source; node is not null; node = VisualTreeHelper.GetParent(node))
            if (node is Page page && Installed.TryGetValue(page, out var bar))
                return bar.FocusBack();
        return false;
    }

    internal static bool FocusFor(Page page) =>
        Installed.TryGetValue(page, out var bar) && bar.FocusBack();

    private bool FocusBack()
    {
        if (BackButton.Visibility != Visibility.Visible) return false;
        if (FocusManager.GetFocusedElement() is Control current)
            _departure = new(current);
        // Exclude Back from the page's automatic initial focus and normal spatial traversal.
        BackButton.IsTabStop = true;
        if (BackButton.Focus(FocusState.Keyboard)) return true;
        BackButton.IsTabStop = false;
        return false;
    }

    internal static bool TryDirection(Frame frame, KeyRoutedEventArgs args)
    {
        if (frame.Content is not Page page || !Installed.TryGetValue(page, out var bar)
            || !Rail.HasFocusWithin(bar.BackButton) || MediaGrid.Direction(args.Key) is not { } direction)
            return false;

        if (direction == GridDirection.Down)
        {
            if (bar._departure?.TryGetTarget(out var target) == true && target.IsLoaded
                && XamlFocusRouter.IsFocusable(target) && target.Focus(FocusState.Keyboard)) return true;
            if (page is IRestoresFocus restores) restores.RestoreFocus();
        }
        return true;
    }

    private void OnClick(object sender, RoutedEventArgs e)
    {
        if ((_frame ?? _page?.Frame) is { } frame) App.GoBack(frame);
    }

    private void OnFocus(object sender, RoutedEventArgs e) => Update(focused: true, animate: _settings.AnimationsEnabled);

    private void OnBlur(object sender, RoutedEventArgs e)
    {
        BackButton.IsTabStop = false;
        Update(focused: false, animate: _settings.AnimationsEnabled);
    }

    private void Update(bool focused, bool animate) =>
        _chrome.Update(new TopBarTabState(false, focused,
            focused ? LayoutColors.TopBarPillFocusedOpacity : LayoutColors.TopBarPillRestOpacity,
            focused ? LayoutColors.TopBarOtherLabelFocusedOpacity : LayoutColors.TopBarOtherLabelRestOpacity), animate);
}
