using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Graphics.Display;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Markup;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// TB-9 back bar (ui-components B.4 Back bar): the wordmark and Back at the content edges of a pushed page, or a sign-in
/// or profile page's wordmark line. Drawn by native/bale-ui in the back bar's own slot (RustBar, kind Back: the top
/// bar's view with one tab anchored on the right edge); this element only hosts it and holds focus. Back's focus,
/// Narrator name and Select live on an invisible button in Back's place. When the Rust bar can't open, nothing is drawn
/// and Back still works (ST-6: the bar tries again when its page is shown again).
/// </summary>
public sealed partial class BackBar : Grid
{
    private const string Title = "Back";
    private const string Icon = "undo-2";

    private static readonly ConditionalWeakTable<Page, BackBar> Installed = new();
    private static readonly Lazy<ControlTemplate> BareTemplate = new(() => (ControlTemplate)XamlReader.Load(
        "<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' TargetType='Button'>"
        + "<Grid Background='Transparent' /></ControlTemplate>"));

    /// <summary>The back bar whose Rust bar is open: the slot holds one, and a newer one ends the older (during a
    /// page transition the incoming page's bar replaces the outgoing one's).</summary>
    private static BackBar? _active;

    private readonly Border _host = new() { IsHitTestVisible = false };
    private readonly Button _back;
    private RustBar? _bar;
    private Frame? _frame;
    private WeakReference<Control>? _departure;
    private string? _tagline;
    private bool _focused;
    /// <summary>Installed on a pushed page (a title page's bar), not owned by a sign-in or profile page.</summary>
    private bool _pushed;

    public BackBar()
    {
        var tokens = LayoutV2.Tokens;
        VerticalAlignment = VerticalAlignment.Top;
        Margin = new Thickness(tokens.ContentLeft, tokens.SafeTop, tokens.Platform.Width - tokens.ContentRight, 0);
        Height = tokens.TopBarHeight;
        _back = new Button
        {
            Template = BareTemplate.Value,
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Center,
            Height = tokens.TopBarHeight,
            Width = BackWidth(expanded: false),
            IsTabStop = false,
            UseSystemFocusVisuals = false,
        };
        AutomationProperties.SetName(_back, Title);
        _back.Click += OnClick;
        _back.GotFocus += (_, _) => SetFocused(true);
        _back.LostFocus += (_, _) =>
        {
            _back.IsTabStop = false;
            SetFocused(false);
        };
        Children.Add(_host);
        Children.Add(_back);
        Loaded += (_, _) => Sync();
        Unloaded += (_, _) => CloseBar();
        _host.SizeChanged += (_, e) =>
        {
            _bar?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RawScale);
            Sync();
        };
    }

    private static float RawScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private static double BackWidth(bool expanded) =>
        TopBarLayout.Width(LayoutV2.Tokens, expanded, RustBarJson.LabelWidth(Title));

    internal static void Install(Frame frame, object content)
    {
        // Inline catalog and collection pages live in the shell's frame, beneath its own top bar.
        if (content is not (RequestDetailPage or SettingsPage or HomeSectionsPage or ServerListPage
            or RustGridPage or RustDetailPage or RustPersonPage
            )
            || content is not Page { Content: Grid root } page || Installed.TryGetValue(page, out _)) return;

        var bar = new BackBar { _frame = frame, _pushed = true };
        Grid.SetRowSpan(bar, Math.Max(1, root.RowDefinitions.Count));
        // Page dialogs and popovers retain their z-order above the bar.
        var index = page switch
        {
            SettingsPage => 2, // Above the accent gradient and the page frame.
            ServerListPage or RustPersonPage => root.Children.ToList().FindIndex(child => child is SkylineModalDialog),
            _ => root.Children.Count,
        };
        root.Children.Insert(index < 0 ? root.Children.Count : index, bar);
        Installed.Add(page, bar);
    }

    /// <summary>Sign-in (ui-pages.md B.2 item 9) owns its bar: a tagline, and Back only where it stays inside the app.</summary>
    internal void Attach(Page page, string tagline)
    {
        Installed.Add(page, this);
        _tagline = tagline;
        Sync();
    }

    internal bool ShowBack
    {
        set
        {
            _back.Visibility = value ? Visibility.Visible : Visibility.Collapsed;
            Sync();
        }
    }

    private bool BackShown => _back.Visibility == Visibility.Visible;

    internal static bool FocusFrom(DependencyObject source)
    {
        for (var node = source; node is not null; node = VisualTreeHelper.GetParent(node))
            if (node is Page page && Installed.TryGetValue(page, out var bar))
                return bar.FocusBack();
        return false;
    }

    /// <summary>
    /// Where a toast goes on a title page (ui-components B.3 item 6), in window epx: Back at its widest (focused, it
    /// grows toward the centre from its fixed outer edge, so the toast never covers it) and the wordmark's right edge,
    /// the leftmost the toast may reach, as the Rust bar lays them out. Null on pages that own their bar (sign-in,
    /// profiles: they have no top bar) and while the bar is down.
    /// </summary>
    internal static (Windows.Foundation.Rect Control, double Limit)? ToastRoom(Page page)
    {
        if (!Installed.TryGetValue(page, out var bar) || !bar._pushed || bar.Visibility != Visibility.Visible
            || !bar.BackShown || bar._host.ActualHeight <= 0
            || bar._bar is not { IsOpen: true } rust || rust.ToastRoom() is not { } room) return null;
        var toWindow = bar._host.TransformToVisual(null);
        return (toWindow.TransformBounds(room.Control), toWindow.TransformPoint(new Windows.Foundation.Point(room.Limit, 0)).X);
    }

    internal static bool FocusFor(Page page) =>
        Installed.TryGetValue(page, out var bar) && bar.FocusBack();

    private bool FocusBack()
    {
        if (!BackShown) return false;
        if (FocusManager.GetFocusedElement() is Control current)
            _departure = new(current);
        // Exclude Back from the page's automatic initial focus and normal spatial traversal.
        _back.IsTabStop = true;
        if (_back.Focus(FocusState.Keyboard)) return true;
        _back.IsTabStop = false;
        return false;
    }

    internal static bool TryDirection(Frame frame, KeyRoutedEventArgs args)
    {
        if (frame.Content is not Page page || !Installed.TryGetValue(page, out var bar)
            || !Rail.HasFocusWithin(bar._back) || XamlFocusRouter.Direction(args.Key) is not { } direction)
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
        if ((_frame ?? FindPage()?.Frame) is { } frame) App.GoBack(frame);
    }

    private Page? FindPage()
    {
        for (DependencyObject? node = this; node is not null; node = VisualTreeHelper.GetParent(node))
            if (node is Page page) return page;
        return null;
    }

    private void SetFocused(bool focused)
    {
        _focused = focused;
        // The invisible button follows the pill's width, so pointer and Narrator bounds match what is drawn.
        _back.Width = BackWidth(focused);
        Sync();
    }

    /// <summary>Opens the Rust bar once this element is laid out (again after a failure, when the page is shown again)
    /// and sends the bar as it is now; Rust animates a change of Back's state.</summary>
    private void Sync()
    {
        if (!IsLoaded || _host.ActualWidth < 1 || _host.ActualHeight < 1) return;
        if (_bar is not { IsOpen: true })
        {
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _bar = RustBar.Open(compositor, container, (float)_host.ActualWidth, (float)_host.ActualHeight, RawScale, RustBarKind.Back);
            if (_active is { } older && older != this) older.Forget();
            if (_bar is null) return;
            _active = this;
            ElementCompositionPreview.SetElementChildVisual(_host, container);
        }
        _bar.Set(Json(_host.RenderSize));
    }

    private void CloseBar()
    {
        _bar?.Dispose();
        Forget();
    }

    /// <summary>Drops this element's hold on the slot (closed, or ended by a newer back bar's open).</summary>
    private void Forget()
    {
        if (_active == this) _active = null;
        if (_bar is null) return;
        _bar = null;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
    }

    private string Json(Windows.Foundation.Size size)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            // The top bar's wordmark in its place, no tab group (ui-components B.4 Back bar).
            RustBarJson.WriteWordmark(json, size);
            if (!string.IsNullOrEmpty(_tagline)) RustBarJson.WriteTagline(json, size, _tagline);
            RustBarJson.WriteStyle(json, size, size.Width / 2, markColor: 0);
            json.WriteStartArray("tabs");
            if (BackShown)
            {
                // Built like a top-bar tab with the other tabs' alphas; never current, so no accent bar. Its outer edge
                // stays on the content edge and it grows toward the centre.
                var state = new TopBarTabState(false, _focused,
                    _focused ? LayoutColors.TopBarPillFocusedOpacity : LayoutColors.TopBarPillRestOpacity,
                    _focused ? LayoutColors.TopBarOtherLabelFocusedOpacity : LayoutColors.TopBarOtherLabelRestOpacity);
                RustBarJson.WriteTab(json, Icon, Title, state, cursor: true, right: size.Width);
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
