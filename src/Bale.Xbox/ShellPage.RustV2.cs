using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The shell's top bar, drawn by native/bale-ui: the wordmark, tabs (pills, icons, the focused tab's label and cursor,
/// the current tab's mark) and avatar in a host inside TopBar, so the bar's own visibility and fades apply. The XAML
/// wordmark, tabs and avatar stay laid out and invisible: the Rust bar reads its places from them, and they are the
/// fallback when the Rust bar fails to open (<see cref="FailRustBar"/>). Each UpdateTopBarFocus sends the tabs'
/// states (TopBarTabState, the same rule as XAML) and Rust animates the change: nothing is sent or drawn per frame.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustBarHost;
    private RustBar? _rustBar;
    private readonly Dictionary<string, double> _rustLabelWidths = new(StringComparer.Ordinal);

    /// <summary>
    /// Set once the Rust bar fails to open in this run: the hidden XAML bar and menus are shown and keyed instead, as the
    /// old `rust-shell off` did. A stopgap while the XAML tree exists; step 4b-2 deletes it with the XAML bar and retries
    /// the Rust bar on the next show instead.
    /// </summary>
    private static bool s_rustBarFailed;

    /// <summary>Whether the XAML bar replaced a Rust bar that failed to open (`rust-shell` stats).</summary>
    internal static bool RustBarFailed => s_rustBarFailed;

    private static bool RustShellOn => !s_rustBarFailed;

    private static float RustBarScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>UpdateTopBarFocus' last step: the Rust bar opened (or the XAML fallback kept) and sent the states now.</summary>
    private void SyncRustBar()
    {
        if (!RustShellOn)
        {
            CloseRustBar();
            return;
        }
        if (TopBar.ActualWidth < 1 || TopBar.ActualHeight < 1 || _tabs.Count == 0) return;
        if (_rustBar is not { IsOpen: true })
        {
            if (_rustBarHost is null)
            {
                _rustBarHost = new Border { IsHitTestVisible = false };
                _rustBarHost.SizeChanged += (_, e) => _rustBar?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                // Under the XAML avatar, over nothing else of the bar's.
                TopBar.Children.Insert(0, _rustBarHost);
                Grid.SetColumnSpan(_rustBarHost, Math.Max(1, TopBar.ColumnDefinitions.Count));
                return; // Laid out on the next pass; UpdateTopBarFocus comes again with focus changes and LayoutUpdated.
            }
            if (_rustBarHost.ActualWidth < 1) return;
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustBar = RustBar.Open(compositor, container, (float)_rustBarHost.ActualWidth, (float)_rustBarHost.ActualHeight, RustBarScale);
            if (_rustBar is null)
            {
                FailRustBar();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustBarHost, container);
        }
        SetXamlBarShown(false);
        EnsureRustKeys();
        _rustBar.Set(RustBarJson(_rustBarHost!));
        // The tabs' widths follow focus: an open menu follows its tab.
        RepositionTopBarMenu();
#if DEBUG_SERVER
        var focusedTab = ShellBarFocus() is { Tab: { } shellTab }
            ? _tabs.FindIndex(t => t.Destination == shellTab)
            : _tabs.FindIndex(t => ButtonFor(t) is { } b && b.FocusState != FocusState.Unfocused);
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var expanded = _tabs.FindIndex(t => ResolveTopBarTab(t, focused).State.Expanded);
        var outlined = expanded >= 0 && ResolveTopBarTab(_tabs[expanded], focused).Cursor;
        _rustBar.Tabs = $"{_tabs.Count}, focused {(focusedTab < 0 ? "none" : $"{focusedTab} {_tabs[focusedTab].Title}")}"
            + $", expanded {(expanded < 0 ? "none" : $"{expanded} {_tabs[expanded].Title} ({(outlined ? "outlined" : "no outline")})")}";
#endif
    }

    /// <summary>
    /// The Rust bar didn't open (RustBar.Open logged why as an error): the XAML bar, its menus and XAML focus take over
    /// for the rest of the run. Removed in step 4b-2 with the XAML bar.
    /// </summary>
    private void FailRustBar()
    {
        s_rustBarFailed = true;
        Log.Info("Rust bar failed to open: showing the XAML bar and menus");
        var hadFocus = _shellHost is { FocusState: not FocusState.Unfocused };
        CloseRustBar();
        CloseRustMenu();
        CloseRustPieces();
        UpdateTopBarFocus();
        if (hadFocus) FocusSelectedTab();
    }

    private void CloseRustBar()
    {
        CloseRustKeys();
        if (_rustBar is null && _rustBarHost is null) return;
        _rustBar?.Dispose();
        _rustBar = null;
        if (_rustBarHost is not null) ElementCompositionPreview.SetElementChildVisual(_rustBarHost, null);
        SetXamlBarShown(true);
    }

    /// <summary>Where a tab's menu hangs while the Rust bar draws: the tab's centre as the Rust bar lays it out, in Root's
    /// epx (its slot spans TopBar). Null without the Rust bar.</summary>
    private double? RustTabCenter(Control tab)
    {
        if (!RustShellOn || _rustBar is not { IsOpen: true } bar || _rustBarHost is null) return null;
        var index = tab.DataContext is TabView view ? _tabs.IndexOf(view) : -1;
        if (bar.TabCenter(index) is not { } center) return null;
        return _rustBarHost.TransformToVisual(Root).TransformPoint(new Point(center, 0)).X;
    }

    /// <summary>
    /// Where a toast goes in the shell's top bar (ui-components B.3 item 6), in window epx: the avatar and the leftmost x
    /// the toast may reach (the tab group's right edge at its widest), as the Rust bar lays them out; the XAML bar's own
    /// elements while the Rust bar is off. Null while the bar or the avatar is hidden.
    /// </summary>
    internal (Rect Control, double Limit)? ToastRoom()
    {
        if (TopBar.Visibility != Visibility.Visible || TopBar.ActualHeight <= 0
            || AvatarButton.Visibility != Visibility.Visible) return null;
        if (_rustBar is { IsOpen: true } bar && _rustBarHost is not null && bar.ToastRoom() is { } room)
        {
            var toWindow = _rustBarHost.TransformToVisual(null);
            var control = toWindow.TransformBounds(room.Control);
            return (control, toWindow.TransformPoint(new Point(room.Limit, 0)).X);
        }
        if (AvatarButton.ActualWidth <= 0) return null;
        var avatar = AvatarButton.TransformToVisual(null).TransformBounds(new Rect(0, 0, AvatarButton.ActualWidth, AvatarButton.ActualHeight));
        var tabs = Tabs.TransformToVisual(null).TransformBounds(new Rect(0, 0, Tabs.ActualWidth, Tabs.ActualHeight));
        return (avatar, tabs.Right);
    }

    /// <summary>The profile picture's file for the Rust bar and menu (null: the initial), set by ShowProfileHeader.</summary>
    private string? _rustAvatarFile;

    internal async void LoadRustAvatar(Uri? avatar)
    {
        try
        {
            string? file = null;
            if (avatar is null) file = null;
            else if (avatar.Scheme == "ms-appx")
                file = System.IO.Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, Uri.UnescapeDataString(avatar.AbsolutePath.TrimStart('/')));
            else file = await Artwork.CachedFileAsync(avatar);
            if (_rustAvatarFile == file) return;
            _rustAvatarFile = file;
            if (RustShellOn)
            {
                SyncRustBar();
                SyncRustMenu();
            }
        }
        catch (Exception ex) { Log.Error("Rust avatar picture", ex); }
    }

    private void SetXamlBarShown(bool shown)
    {
        AvatarButton.Opacity = shown ? 1 : 0;
        if (Wordmark.Parent is UIElement wordmark) wordmark.Opacity = shown ? 1 : 0;
        Tabs.Opacity = shown ? 1 : 0;
    }

    private static string RustIcon(TopBarTab destination) => destination switch
    {
        TopBarTab.Search => "search",
        TopBarTab.Home => "house",
        TopBarTab.Movies => "film",
        TopBarTab.Series => "tv",
        TopBarTab.Music => "music",
        TopBarTab.Audiobooks => "book-headphones",
        TopBarTab.Mixed => "layers",
        TopBarTab.ForYou => "sparkles",
        _ => "calendar",
    };

    /// <summary>A label's advance as TopBarChrome measures it (Inter, body size, regular).</summary>
    private double RustLabelWidth(string title)
    {
        if (_rustLabelWidths.TryGetValue(title, out var width)) return width;
        var text = new TextBlock { Text = title, FontFamily = LayoutV2.Inter, FontSize = LayoutV2.Tokens.Body.Size, FontWeight = FontWeights.Normal };
        text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        return _rustLabelWidths[title] = text.DesiredSize.Width;
    }

    private static uint Rgb(uint argb) => argb & 0xFFFFFF;

    private string RustBarJson(UIElement host)
    {
        var tokens = LayoutV2.Tokens;
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var probe = new TextBlock { Text = "Ag", FontFamily = LayoutV2.Inter, FontSize = tokens.Body.Size };
        probe.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var labelLine = probe.DesiredSize.Height;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject("wordmark");
            var mark = Wordmark.TransformToVisual(host).TransformBounds(new Rect(0, 0, Wordmark.ActualWidth, Wordmark.ActualHeight));
            json.WriteStartArray("rect");
            foreach (var v in new[] { mark.X, mark.Y, mark.Width, mark.Height }) json.WriteNumberValue(Math.Round(v, 2));
            json.WriteEndArray();
            json.WriteString("text", Wordmark.Text);
            json.WriteNumber("size", Wordmark.FontSize);
            json.WriteNumber("line", Math.Round(Wordmark.ActualHeight, 2));
            json.WriteNumber("spacing", Math.Round(Wordmark.CharacterSpacing / 1000.0 * Wordmark.FontSize, 3));
            json.WriteNumber("color", LayoutColors.TopBarWordmark);
            json.WriteEndObject();

            json.WriteStartObject("style");
            var bar = TopBar.TransformToVisual(host).TransformBounds(new Rect(0, 0, TopBar.ActualWidth, TopBar.ActualHeight));
            // Tabs is centred in TopBar, vertically and across.
            json.WriteNumber("center", Math.Round(bar.X + bar.Width / 2, 2));
            json.WriteNumber("top", Math.Round(bar.Y + (bar.Height - tokens.TopBarHeight) / 2, 2));
            json.WriteNumber("height", tokens.TopBarHeight);
            json.WriteNumber("gap", tokens.GapSmall);
            json.WriteNumber("icon", tokens.TopBarIconSize);
            json.WriteNumber("icon_inset", TopBarLayout.IconInset(tokens));
            json.WriteNumber("label_left", TopBarLayout.LabelLeft(tokens));
            // As TopBarChrome: lifted like every button label.
            json.WriteNumber("label_top", Math.Round((tokens.TopBarHeight - labelLine - tokens.ButtonLabelMarginBottom) / 2, 2));
            json.WriteNumber("label_line", Math.Round(labelLine, 2));
            json.WriteNumber("label_size", tokens.Body.Size);
            json.WriteNumber("label_color", LayoutColors.TopBarLabel);
            json.WriteNumber("pill_color", LayoutColors.TopBarPill);
            json.WriteNumber("cursor_color", LayoutColors.TopBarCursor);
            json.WriteNumber("cursor_width", tokens.TopBarCursor);
            var accent = _topBarMark.Color;
            json.WriteNumber("mark_color", (uint)accent.A << 24 | (uint)accent.R << 16 | (uint)accent.G << 8 | accent.B);
            json.WriteNumber("mark_height", tokens.TopBarMarkHeight);
            json.WriteNumber("fade_ms", LayoutTokens.TopBarFadeMilliseconds);
            json.WriteNumber("move_ms", TopBarLayout.FocusMilliseconds);
            json.WriteEndObject();

            json.WriteStartArray("shade");
            foreach (var v in new double[] { Rgb(LayoutColors.ArtworkTextShadow), LayoutColors.ArtworkTextShadowOpacity, tokens.ArtworkTextShadowBlur, tokens.ArtworkTextShadowOffsetY })
                json.WriteNumberValue(v);
            json.WriteEndArray();
            json.WriteStartArray("wordmark_shade");
            foreach (var v in new double[] { Rgb(LayoutColors.TopBarWordmarkShadow), LayoutColors.TopBarWordmarkShadowOpacity, tokens.TopBarWordmarkShadowBlur, 0 })
                json.WriteNumberValue(v);
            json.WriteEndArray();

            // SkylineAvatarStyle at the bar's right end, as TopBar right-aligns it.
            var side = tokens.TopBarHeight;
            json.WriteStartObject("avatar");
            json.WriteStartArray("rect");
            foreach (var v in new[] { host.RenderSize.Width - side, (host.RenderSize.Height - side) / 2, side, side }) json.WriteNumberValue(Math.Round(v, 2));
            json.WriteEndArray();
            json.WriteString("initial", AvatarInitial.Text);
            json.WriteNumber("size", tokens.Body.Size);
            json.WriteNumber("initial_color", 0xFFEDEDEDu);
            json.WriteNumber("fill", 0x2EFFFFFFu);
            json.WriteNumber("ring", 0x2EFFFFFFu);
            json.WriteNumber("ring_focused", 0xFFEDEDEDu);
            json.WriteBoolean("focused", _shellModel?.State is ({ X: 2 }, _));
            json.WriteString("picture", _rustAvatarFile ?? string.Empty);
            json.WriteEndObject();

            json.WriteStartArray("tabs");
            foreach (var item in _tabs)
            {
                var label = RustLabelWidth(item.Title);
                var (state, cursor) = ResolveTopBarTab(item, focused);
                json.WriteStartObject();
                json.WriteString("icon", RustIcon(item.Destination));
                json.WriteString("title", item.Title);
                json.WriteStartArray("widths");
                json.WriteNumberValue(Math.Round(TopBarLayout.Width(tokens, false, label), 2));
                json.WriteNumberValue(Math.Round(TopBarLayout.Width(tokens, true, label), 2));
                json.WriteEndArray();
                json.WriteStartArray("marks");
                foreach (var expanded in new[] { false, true })
                {
                    var m = TopBarLayout.Mark(tokens, expanded, label);
                    json.WriteStartArray();
                    json.WriteNumberValue(Math.Round(m.X, 2));
                    json.WriteNumberValue(Math.Round(m.Y, 2));
                    json.WriteNumberValue(Math.Round(m.Width, 2));
                    json.WriteEndArray();
                }
                json.WriteEndArray();
                json.WriteBoolean("current", state.Current);
                json.WriteBoolean("expanded", state.Expanded);
                json.WriteBoolean("cursor", state.Expanded && cursor);
                json.WriteNumber("pill", state.PillOpacity);
                json.WriteNumber("ink", state.IconOpacity);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
