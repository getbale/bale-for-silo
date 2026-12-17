using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Controls;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The shell's top bar, drawn by native/bale-ui: the wordmark, tabs (pills, icons, the focused tab's label and cursor,
/// the current tab's mark) and avatar in a host inside TopBar, so the bar's own visibility and fades apply. Every place
/// comes from the layout tokens and the text measured at the tokens' styles; every label from the tabs and the profile.
/// Each UpdateTopBarFocus sends the tabs' states (TopBarTabState) and Rust animates the change: nothing is sent or drawn
/// per frame. When the bar fails to open there is no bar (the log and `rust-shell` stats say why) and the next page or
/// app resume tries again (<see cref="RetryRustBar"/>); meanwhile Back still navigates and Up from a page does nothing.
/// </summary>
public sealed partial class ShellPage
{
    private Border? _rustBarHost;
    private RustBar? _rustBar;
    private readonly Dictionary<string, double> _rustLabelWidths = new(StringComparer.Ordinal);
    private (double Width, double Height, double Spacing)? _rustWordmark;

    /// <summary>
    /// False after the Rust bar failed to open: SyncRustBar doesn't try again on every focus move or layout pass, only
    /// once <see cref="RetryRustBar"/> (the next page, the shell shown again, the app resumed) allows one more attempt.
    /// </summary>
    private bool _rustBarMayOpen = true;

    /// <summary>Whether the last attempt to open a shell's Rust bar failed and no bar is up (`rust-shell` stats).</summary>
    internal static bool RustBarDown { get; private set; }

    private static float RustBarScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>UpdateTopBarFocus' last step: the Rust bar opened (or, after a failure, left down) and sent the states now.</summary>
    private void SyncRustBar()
    {
        if (TopBar.ActualWidth < 1 || TopBar.ActualHeight < 1 || _tabs.Count == 0) return;
        if (_rustBar is not { IsOpen: true })
        {
            if (_rustBarHost is null)
            {
                _rustBarHost = new Border { IsHitTestVisible = false };
                _rustBarHost.SizeChanged += (_, e) => _rustBar?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, RustBarScale);
                TopBar.Children.Insert(0, _rustBarHost);
                return; // Laid out on the next pass; UpdateTopBarFocus comes again with focus changes and TopBar's SizeChanged.
            }
            if (_rustBarHost.ActualWidth < 1 || !_rustBarMayOpen) return;
            var compositor = Window.Current.Compositor;
            var container = compositor.CreateContainerVisual();
            _rustBar = RustBar.Open(compositor, container, (float)_rustBarHost.ActualWidth, (float)_rustBarHost.ActualHeight, RustBarScale);
            if (_rustBar is null)
            {
                FailRustBar();
                return;
            }
            RustBarDown = false;
            ElementCompositionPreview.SetElementChildVisual(_rustBarHost, container);
            Log.Info("Rust bar open");
        }
        EnsureRustKeys();
        _rustBar.Set(RustBarJson(_rustBarHost!));
        // The tabs' widths follow focus: an open menu follows its tab.
        QueueRustPieces();
#if DEBUG_SERVER
        var focusedTab = ShellBarFocus() is { Tab: { } shellTab } ? _tabs.FindIndex(t => t.Destination == shellTab) : -1;
        var expanded = _tabs.FindIndex(t => ResolveTopBarTab(t).State.Expanded);
        var outlined = expanded >= 0 && ResolveTopBarTab(_tabs[expanded]).Cursor;
        _rustBar.Tabs = $"{_tabs.Count}, focused {(focusedTab < 0 ? "none" : $"{focusedTab} {_tabs[focusedTab].Title}")}"
            + $", expanded {(expanded < 0 ? "none" : $"{expanded} {_tabs[expanded].Title} ({(outlined ? "outlined" : "no outline")})")}";
#endif
    }

    /// <summary>
    /// The Rust bar didn't open (RustBar.Open logged why as an error, once for this attempt): no bar, no menus, no shell
    /// keys until the next attempt. Focus that was on the bar goes to the page.
    /// </summary>
    private void FailRustBar()
    {
        RustBarDown = true;
        _rustBarMayOpen = false;
        Log.Info("Rust bar down: the next page or app resume tries again");
        var hadFocus = ShellHasFocus;
        ClosePanels();
        CloseRustBar();
        if (hadFocus) FocusShellContent();
    }

    /// <summary>The next page, the shell shown again or the app resumed: a bar that failed to open may try once more.</summary>
    internal void RetryRustBar()
    {
        if (_rustBarMayOpen || _rustBar is { IsOpen: true }) return;
        _rustBarMayOpen = true;
        UpdateTopBarFocus();
    }

    private void CloseRustBar()
    {
        CloseRustKeys();
        CloseRustMenu();
        CloseRustPieces();
        if (_rustBar is null) return;
        _rustBar.Dispose();
        _rustBar = null;
        if (_rustBarHost is not null) ElementCompositionPreview.SetElementChildVisual(_rustBarHost, null);
    }

#if DEBUG_SERVER
    /// <summary>POST /rust-shell?fail=on: the open bar closes as if it had failed (RustBar.FailOpens makes the next opens
    /// fail too).</summary>
    internal void DebugFailRustBar()
    {
        if (_rustBar is not { IsOpen: true }) return;
        Log.Error("Rust bar", new InvalidOperationException("closed by rust-shell?fail=on"));
        FailRustBar();
    }
#endif

    /// <summary>Where a tab's menu hangs: the tab's centre as the Rust bar lays it out, in Root's epx (its slot spans
    /// TopBar). Null without the Rust bar.</summary>
    private double? RustTabCenter(TabView tab)
    {
        if (_rustBar is not { IsOpen: true } bar || _rustBarHost is null) return null;
        if (bar.TabCenter(_tabs.IndexOf(tab)) is not { } center) return null;
        return _rustBarHost.TransformToVisual(Root).TransformPoint(new Point(center, 0)).X;
    }

    /// <summary>
    /// Where a toast goes in the shell's top bar (ui-components B.3 item 6), in window epx: the avatar and the leftmost x
    /// the toast may reach (the tab group's right edge at its widest), as the Rust bar lays them out. Null while the bar
    /// is hidden or down.
    /// </summary>
    internal (Rect Control, double Limit)? ToastRoom()
    {
        if (TopBar.Visibility != Visibility.Visible || TopBar.ActualHeight <= 0) return null;
        if (_rustBar is not { IsOpen: true } bar || _rustBarHost is null || bar.ToastRoom() is not { } room) return null;
        var toWindow = _rustBarHost.TransformToVisual(null);
        var control = toWindow.TransformBounds(room.Control);
        return (control, toWindow.TransformPoint(new Point(room.Limit, 0)).X);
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
            SyncRustBar();
            SyncRustMenu();
        }
        catch (Exception ex) { Log.Error("Rust avatar picture", ex); }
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

    /// <summary>The wordmark's box and tracking at its style (TopBarChrome.StyleWordmark), measured once.</summary>
    private (double Width, double Height, double Spacing) RustWordmark()
    {
        if (_rustWordmark is { } known) return known;
        var text = new TextBlock { Text = TopBarChrome.WordmarkText };
        TopBarChrome.StyleWordmark(text);
        text.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        (double Width, double Height, double Spacing) measured =
            (text.DesiredSize.Width, text.DesiredSize.Height, text.CharacterSpacing / 1000.0 * text.FontSize);
        if (measured.Height >= 1) _rustWordmark = measured;
        return measured;
    }

    private string RustBarJson(UIElement host)
    {
        var tokens = LayoutV2.Tokens;
        var probe = new TextBlock { Text = "Ag", FontFamily = LayoutV2.Inter, FontSize = tokens.Body.Size };
        probe.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        var labelLine = probe.DesiredSize.Height;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartObject("wordmark");
            // At the bar's left end, centred in its height (ui-components B.4 Top bar).
            var size = host.RenderSize;
            var (markWidth, markHeight, spacing) = RustWordmark();
            json.WriteStartArray("rect");
            foreach (var v in new[] { 0, (size.Height - markHeight) / 2, markWidth, markHeight }) json.WriteNumberValue(Math.Round(v, 2));
            json.WriteEndArray();
            json.WriteString("text", TopBarChrome.WordmarkText);
            json.WriteNumber("size", tokens.Body.Size);
            json.WriteNumber("line", Math.Round(markHeight, 2));
            json.WriteNumber("spacing", Math.Round(spacing, 3));
            json.WriteNumber("color", LayoutColors.TopBarWordmark);
            json.WriteEndObject();

            json.WriteStartObject("style");
            // The tab group is centred in the bar (the host spans it), vertically and across.
            json.WriteNumber("center", Math.Round(size.Width / 2, 2));
            json.WriteNumber("top", Math.Round((size.Height - tokens.TopBarHeight) / 2, 2));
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
            var accent = _topBarMark;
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

            // The avatar at the bar's right end, a circle the bar's height.
            var side = tokens.TopBarHeight;
            json.WriteStartObject("avatar");
            json.WriteStartArray("rect");
            foreach (var v in new[] { size.Width - side, (size.Height - side) / 2, side, side }) json.WriteNumberValue(Math.Round(v, 2));
            json.WriteEndArray();
            json.WriteString("initial", _profileInitial);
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
                var (state, cursor) = ResolveTopBarTab(item);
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
