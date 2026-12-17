#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Requests;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Under the debug switch `rust-requests` (DebugRustRequests), native/bale-ui draws the Requests page's marquee, its
/// rows of request posters and its loading, empty and error states in a host over the page. The XAML page stays laid
/// out, invisible, and keeps the data and every action. Rust draws the backdrop and tint behind the rows, with the toast and
/// the long-press action dialog over it. Select on a card is timed here as on the XAML rows (a short press opens the
/// card through OpenCard, a 500 ms hold or Menu opens ShowActions); Retry goes through OnRetryClick; the preview
/// follows the Rust focus through the same 150 ms dwell.
/// </summary>
public sealed partial class RequestsPage
{
    private readonly RustAvatarPicture _rustBackground = new();
    private Windows.UI.Color? _rustTint;
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustRedirectsHooked;
    private (int Row, int Card) _rustFocus = (-1, -1);
    private RequestCardView? _rustPressed;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    // RequestTint and the XAML brushes: SkylineRequestAmber/Sky/Emerald/Rose; a neutral dot is SkylineSecondary, a
    // neutral current stage stays at SkylineRequestTrackRest.
    private const uint Amber = 0xFFF59E0B, Sky = 0xFF38BDF8, Emerald = 0xFF34D399, Rose = 0xFFFB7185;
    private const uint NeutralDot = 0xBFEDEDED, TrackRest = 0x24FFFFFF;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private Grid PageRoot => (Grid)Content;

    /// <summary>Whether <paramref name="source"/> is the Rust page: its keys are its own, not the focus router's.</summary>
    internal bool RustOwnsFocus(DependencyObject? source) => _rust is not null && ReferenceEquals(source, _rustHost);

    private bool RustFocused => _rust is not null && _rustHost is { FocusState: not FocusState.Unfocused };

    /// <summary>Opens or closes the Rust page as the switch and the page are now, then sends it.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustRequests.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        var root = PageRoot;
        if (_rust is null && (root.ActualWidth < 1 || root.ActualHeight < 1))
        {
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        if (_rust is null)
        {
            if (_rustHost is null)
            {
                _rustHost = new RustGridHost
                {
                    HorizontalAlignment = HorizontalAlignment.Stretch,
                    VerticalAlignment = VerticalAlignment.Stretch,
                    IsTabStop = true,
                    UseSystemFocusVisuals = false,
                    XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
                    Title = "Requests",
                };
                _rustHost.SizeChanged += (_, e) =>
                {
                    _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                    SendRust();
                };
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                root.Children.Insert(root.Children.IndexOf(ErrorPanel) + 1, _rustHost);
            }
            if (!_rustRedirectsHooked)
            {
                // XAML focus that lands on the invisible page (a closed dialog, the router) moves to Rust; focus that
                // would land there from outside the page (the top bar while the switch flips mid-page) stays put.
                _rustRedirectsHooked = true;
                StateOwner.GettingFocus += KeepOutsideFocus;
                RetryButton.GettingFocus += KeepOutsideFocus;
                Rows.GettingFocus += KeepOutsideFocus;
                StateOwner.GotFocus += (_, _) => FocusRust();
                RetryButton.GotFocus += (_, _) => FocusRust();
                Rows.GotFocus += (_, _) => FocusRust();
                Rows.SizeChanged += (_, _) => SendRust();
                ArtBox.SizeChanged += (_, _) => SendRust();
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenRequests(compositor, _rustContainer, (float)root.ActualWidth, (float)root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            SetXamlShown(false);
            _art?.Hide();
            if (_preview is { } preview) ShowPreview(preview);
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void SetXamlShown(bool shown)
    {
        Wash.Opacity = ArtBox.Opacity = shown ? 1 : 0;
        MarqueeRegion.Opacity = RowsScroller.Opacity = StateOwner.Opacity = ErrorPanel.Opacity = shown ? 1 : 0;
        MarqueeRegion.IsHitTestVisible = RowsScroller.IsHitTestVisible = StateOwner.IsHitTestVisible = ErrorPanel.IsHitTestVisible = shown;
    }

    private void KeepOutsideFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (_rust is null || args.OldFocusedElement is not DependencyObject old) return;
        if (!XamlFocusRouter.Within(old, this)) args.TryCancel();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        PageRoot.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        SyncRust();
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        if (_rust is not null && focused is not null && XamlFocusRouter.Within(focused, this) && !XamlFocusRouter.Within(focused, ActionDialog))
            FocusRust();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            PageRoot.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        if (_rustHost is null) return;
        var hadFocus = _rustHost.FocusState != FocusState.Unfocused;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustTint = null;
        _rustBackground.Show(null, SendRust);
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustLife?.Cancel();
        _rustLife = null;
        _rustPictures.Clear();
        _rustFocus = (-1, -1);
        _rustPressed = null;
        SetXamlShown(true);
        if (_active && _preview is { } preview) ShowPreview(preview);
        if (hadFocus && _active) FocusContent();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private static uint TintArgb(RequestTint tint, bool dot) => tint switch
    {
        RequestTint.Amber => Amber,
        RequestTint.Sky => Sky,
        RequestTint.Emerald => Emerald,
        RequestTint.Rose => Rose,
        _ => dot ? NeutralDot : TrackRest,
    };

    /// <summary>The page as the XAML page has it now: its state, the preview's marquee and the rows with their places.</summary>
    private async void RefreshRustBackground()
    {
        await Dispatcher.RunIdleAsync(_ => SendRust());
    }

    private void SendRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        var backdrop = _preview?.Item.BackdropUrl;
        if (backdrop is null) _rustTint = null;
        _rustBackground.Show(backdrop, RefreshRustBackground);
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            var state = ErrorPanel.Visibility == Visibility.Visible ? "error"
                : LoadingPanel.Visibility == Visibility.Visible && StateOwner.Visibility == Visibility.Visible ? "loading"
                : EmptyPanel.Visibility == Visibility.Visible && StateOwner.Visibility == Visibility.Visible ? "empty"
                : RowsScroller.Visibility == Visibility.Visible ? "rows" : "loading";
            json.WriteString("state", state);
            var position = ArtBox.TransformToVisual(host).TransformPoint(default);
            var mask = GradientBitmap.PixelSize(ArtBox);
            var wash = GradientBitmap.PixelSize(Wash);
            json.WriteStartObject("background");
            json.WriteStartArray("rect");
            json.WriteNumberValue(position.X);
            json.WriteNumberValue(position.Y);
            json.WriteNumberValue(ArtBox.ActualWidth);
            json.WriteNumberValue(ArtBox.ActualHeight);
            json.WriteEndArray();
            json.WriteNumber("mask_w", mask.Width);
            json.WriteNumber("mask_h", mask.Height);
            json.WriteNumber("wash_w", wash.Width);
            json.WriteNumber("wash_h", wash.Height);
            json.WriteBoolean("expected", backdrop is not null);
            if (_rustBackground.PathOnDisk is { } path) json.WriteString("path", path);
            if (_rustTint is { } tint) json.WriteNumber("tint", ((uint)tint.A << 24) | ((uint)tint.R << 16) | ((uint)tint.G << 8) | tint.B);
            json.WriteEndObject();
            json.WriteString("loading", "Loading Requests");
            Pair(json, "empty", "Nothing here yet", "Use Search to find a movie or series to request");
            Pair(json, "error", ErrorText.Text, RetryButton.Content as string ?? string.Empty);
            if (_preview?.Item is { } item)
            {
                json.WriteStartObject("marquee");
                json.WriteString("title", item.Title);
                json.WriteString("facts", item.Facts);
                json.WriteString("overview", item.Overview ?? string.Empty);
                var progress = item.Progress is { Display: not RequestDisplay.Unavailable } value ? value : null;
                if (progress is null)
                {
                    json.WriteNull("status");
                    json.WriteNull("track");
                }
                else
                {
                    json.WriteStartObject("status");
                    json.WriteString("label", item.StatusText);
                    json.WriteNumber("tint", TintArgb(progress.Tint, dot: true));
                    json.WriteEndObject();
                    json.WriteStartObject("track");
                    json.WriteNumber("done", progress.CompletedSteps);
                    json.WriteNumber("current", progress.CurrentStep ?? -1);
                    json.WriteNumber("tint", TintArgb(progress.Tint, dot: false));
                    json.WriteEndObject();
                }
                WriteMarqueeTops(json);
                json.WriteEndObject();
            }
            else json.WriteNull("marquee");
            json.WriteStartArray("rows");
            double estimate = 0;
            for (var index = 0; index < _rows.Count; index++)
            {
                var row = _rows[index];
                var (top, art) = RowPlace(index, row, estimate);
                // An unmeasured row: the header, the rail's inset, the poster, its caption block, the inset and row gap.
                estimate = top + art + 132 + 11 + 15 + 2 + 15.48 + 13 + 14;
                json.WriteStartObject();
                json.WriteString("key", row.Key);
                // MediaRail shows the eyebrow in capitals.
                json.WriteString("eyebrow", row.Eyebrow?.ToUpper() ?? string.Empty);
                json.WriteString("title", row.Title);
                json.WriteNumber("top", top);
                json.WriteNumber("art", art);
                json.WriteStartArray("cards");
                foreach (var card in row.Cards) WriteCard(json, card.Item);
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        rust.SetRequests(Encoding.UTF8.GetString(stream.ToArray()));

        static void Pair(Utf8JsonWriter json, string name, string first, string second)
        {
            json.WriteStartArray(name);
            json.WriteStringValue(first);
            json.WriteStringValue(second);
            json.WriteEndArray();
        }
    }

    /// <summary>Where the invisible XAML marquee laid out its parts (tops in epx from the page's top): title, facts,
    /// overview, the status line and the track's bar. Nothing when it isn't laid out yet.</summary>
    private void WriteMarqueeTops(Utf8JsonWriter json)
    {
        try
        {
            MarqueeRegion.UpdateLayout();
            if (MarqueeTitle.ActualHeight <= 0)
            {
                json.WriteNull("tops");
                return;
            }
            var root = PageRoot;
            double Top(FrameworkElement element) => element.TransformToVisual(root).TransformPoint(new Point(0, 0)).Y;
            json.WriteStartArray("tops");
            json.WriteNumberValue(Top(MarqueeTitle));
            json.WriteNumberValue(Top(MarqueeFacts));
            json.WriteNumberValue(Top(MarqueeOverview));
            json.WriteNumberValue(Top(PreviewStatus.LabelLine));
            json.WriteNumberValue(Top(PreviewTrack.TrackBar));
            json.WriteEndArray();
        }
        catch (Exception ex)
        {
            Log.Error("Rust requests marquee place", ex);
            json.WriteNull("tops");
        }
    }

    /// <summary>RequestPoster.Render: an own request shows its status and no badge; another title its year and badge.</summary>
    private void WriteCard(Utf8JsonWriter json, RequestTitle item)
    {
        var own = item.Record is not null;
        json.WriteStartObject();
        json.WriteString("key", item.Key);
        json.WriteString("title", item.Title);
        json.WriteString("year", !own && item.Year is > 0 ? item.Year.Value.ToString() : string.Empty);
        if (own && item.Progress is { } progress)
        {
            json.WriteStartObject("status");
            json.WriteString("label", progress.ShortLabel);
            json.WriteNumber("tint", TintArgb(progress.Tint, dot: true));
            json.WriteEndObject();
        }
        else json.WriteNull("status");
        var (badge, disc) = own ? ("none", 0u) : item.Progress?.Display switch
        {
            RequestDisplay.Pending => ("clock", Amber),
            RequestDisplay.OnTheWay => ("download", Sky),
            RequestDisplay.InLibrary => ("check", Emerald),
            RequestDisplay.Declined or RequestDisplay.Failed => ("attention", Rose),
            _ => ("none", 0u),
        };
        json.WriteString("badge", badge);
        json.WriteNumber("disc", disc);
        if (item.PosterUrl is { } poster)
        {
            _rustPictures[poster.AbsoluteUri] = poster;
            json.WriteString("poster", poster.AbsoluteUri);
        }
        else json.WriteNull("poster");
        json.WriteString("name", string.Join(", ", new[] { item.Title, item.Year?.ToString(), item.Progress?.ShortLabel }.Where(value => value is not null)));
        json.WriteEndObject();
    }

    /// <summary>Row <paramref name="index"/>'s top in the rows' panel and its art's top under it, as the invisible XAML
    /// rows are laid out; an estimate until they are.</summary>
    private (double Top, double Art) RowPlace(int index, RequestRowView row, double estimate)
    {
        var header = (string.IsNullOrEmpty(row.Eyebrow) ? 0 : 15.48 + 2) + 18.92 + 2 + 13;
        try
        {
            if (Rows.ContainerFromIndex(index) is UIElement container && row.Rail?.List is Control list
                && container.ActualSize.Y > 0)
            {
                var top = container.TransformToVisual(Rows).TransformPoint(new Point(0, 0)).Y;
                var art = list.TransformToVisual(container).TransformPoint(new Point(0, 0)).Y + list.Padding.Top;
                return (top, art);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust requests row place", ex);
        }
        return (estimate, header);
    }

    /// <summary>A poster through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverRustPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (_rustPictures.GetValueOrDefault(key) is { } uri) path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust requests picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.RequestsPicture(key, path);
    }

    /// <summary>Focus on the Rust page: the remembered card of the remembered row (the first card when
    /// <paramref name="first"/>), or whatever the state has. False until the host takes focus.</summary>
    private bool FocusRust(bool first = false)
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        if (_rows.Count > 0)
        {
            if (first) rust.FocusRequests(-1, 0);
            else
            {
                var row = _lastRow is { } last && _rows.Contains(last) ? last : _rows[0];
                var card = row.LastFocused is { } remembered ? Math.Max(0, row.Cards.IndexOf(remembered)) : 0;
                rust.FocusRequests(_rows.IndexOf(row), card);
            }
        }
        return host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused;
    }

    private RequestCardView? RustCard() =>
        _rustFocus is var (row, card) && row >= 0 && row < _rows.Count && card >= 0 && card < _rows[row].Cards.Count
            ? _rows[row].Cards[card] : null;

    /// <summary>The page's preview key handler while the Rust page has focus: Select and Menu on a card are timed
    /// here; directions go to the host. True when the XAML handler must not run.</summary>
    private bool RustPreviewKeyDown(KeyRoutedEventArgs args)
    {
        if (!RustFocused || ActionDialog.IsOpen) return false;
        switch (args.Key)
        {
            case VirtualKey.Up or VirtualKey.Down or VirtualKey.Left or VirtualKey.Right
                or VirtualKey.GamepadDPadUp or VirtualKey.GamepadDPadDown or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadDPadRight
                or VirtualKey.GamepadLeftThumbstickUp or VirtualKey.GamepadLeftThumbstickDown
                or VirtualKey.GamepadLeftThumbstickLeft or VirtualKey.GamepadLeftThumbstickRight:
                _focusVersion++;
                CancelPress();
                _rustPressed = null;
                return true;
            case VirtualKey.Application or VirtualKey.GamepadMenu when RustCard() is { } card:
                args.Handled = true;
                if (!args.KeyStatus.WasKeyDown) ShowActions(card);
                return true;
            case VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA when RustCard() is { } card:
                args.Handled = true;
                if (args.KeyStatus.WasKeyDown || _heldKey is not null) return true;
                _rustPressed = card;
                _heldKey = args.Key;
                _longPress = false;
                _holdTimer.Start();
                return true;
            default:
                return true;
        }
    }

    /// <summary>The release of a timed Select: a short press opens the card it started on.</summary>
    private bool RustPreviewKeyUp(KeyRoutedEventArgs args)
    {
        if (_rust is null || _rustPressed is null) return false;
        if (_heldKey != args.Key) return true;
        args.Handled = true;
        var card = !_longPress && ReferenceEquals(RustCard(), _rustPressed) ? _rustPressed : null;
        CancelPress();
        _rustPressed = null;
        if (card is not null) OpenCard(card);
        return true;
    }

    /// <summary>The hold elapsed on a Rust card: the action dialog for it.</summary>
    private bool RustHoldElapsed()
    {
        if (_rust is null || _rustPressed is not { } card) return false;
        if (ReferenceEquals(RustCard(), card)) ShowActions(card);
        return true;
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                _entryPending = false;
                ShellPage.Current?.FocusRequestsAvatar();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back takes the key, as from the XAML rows.
        }
    }

    private void OnRustEvent(DebugRustUi.RequestsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case DebugRustUi.RequestsEventKind.Focus:
                _rustFocus = (first, second);
                var flat = first >= 0 && first < _rows.Count && second >= 0
                    ? _rows.Take(first).Sum(row => row.Cards.Count) + second : -1;
                _rustHost?.FocusChanged(flat, text);
                // Only a move the viewer made: the page's own sends must not move the remembered card.
                if (!RustFocused || _updating || _leaving || RustCard() is not { } card) break;
                var focusedRow = _rows[first];
                _lastRow = focusedRow;
                focusedRow.LastFocused = card;
                if (ReferenceEquals(card, _pendingPreview) && ReferenceEquals(card, _preview)) break;
                _pendingPreview = card;
                _previewTimer.Stop();
                _previewTimer.Start();
                break;
            case DebugRustUi.RequestsEventKind.Retry:
                OnRetryClick(this, new RoutedEventArgs());
                break;
            case DebugRustUi.RequestsEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
#endif
