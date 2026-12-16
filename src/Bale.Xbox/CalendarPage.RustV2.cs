#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Under the debug switch `rust-calendar` (DebugRustCalendar), native/bale-ui draws the Calendar's header (the month
/// button, the filter and the day strip) and the selected day under it (the release cards with the art CalendarArtwork
/// chose, the loading tiles, the empty day, the error with Retry) in a host over the page. The XAML page stays laid
/// out, invisible, and keeps every action and the data: the month button and the filter are pressed through their XAML
/// buttons (the picker and the menu still open from them), a day step or Down on the strip goes through SelectDay and
/// EnterGrid, a card opens through OpenRelease and Retry through OnRetry. The picker keeps its XAML buttons for input.
/// </summary>
public sealed partial class CalendarPage
{
    private const int RustMonth = 0, RustFilter = 1, RustStrip = 2;
    private RustGridHost? _rustHost;
    private RustCardMenuHost? _rustCardMenu;
    private int _rustCard = -1;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustRedirectsHooked;
    /// <summary>How many days the selection moved since the header was last sent: the strip slides that far.</summary>
    private int _rustSlide;
    private const int RustGrid = 3;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>Whether <paramref name="source"/> is the Rust header: its keys are its own, not the focus router's.</summary>
    internal bool RustOwnsFocus(DependencyObject? source) => _rust is not null && ReferenceEquals(source, _rustHost);

    /// <summary>Whether the Rust header has focus on its strip (LB/RB jump a week from there).</summary>
    private bool RustStripFocused => _rust is not null && _rustHost is { } host && host.FocusState != FocusState.Unfocused
        && _rustAt == RustStrip;

    private int _rustAt = RustStrip;

    /// <summary>Opens or closes the Rust header as the switch and the page are now, then sends it.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustCalendar.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        if (_rust is null && (Root.ActualWidth < 1 || Root.ActualHeight < 1))
        {
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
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
                    Title = "Calendar",
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rustCardMenu?.KeyUp(e) == true) return;
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                Root.Children.Insert(Root.Children.IndexOf(DayContent) + 1, _rustHost);
                _rustCardMenu = new RustCardMenuHost(this, Root, _rustHost, () => _rust, RustCalendarCardTarget);
            }
            if (!_rustRedirectsHooked)
            {
                // XAML focus that lands on the invisible header (the focus router, a closed picker or menu) moves to Rust.
                _rustRedirectsHooked = true;
                // Focus that would land on the invisible buttons from outside the page (the top bar while the switch
                // flips mid-page) stays where it is; from the picker or the filter menu it moves to the Rust buttons.
                MonthButton.GettingFocus += KeepOutsideFocus;
                FilterButton.GettingFocus += KeepOutsideFocus;
                MonthButton.GotFocus += (_, _) => FocusRust(RustMonth);
                FilterButton.GotFocus += (_, _) => FocusRust(RustFilter);
                DayStrip.GotFocus += (_, _) => FocusRust(RustStrip);
                Releases.GotFocus += (_, e) =>
                {
                    // XAML falls back onto the hidden list's first card (a closing card menu); while Rust is
                    // already on the grid, it keeps its own card.
                    if (_rust is null) return;
                    if (_rustAt == RustGrid && _rustCard >= 0) FocusRust(RustGrid, _rustCard);
                    else FocusRust(RustGrid, _grid.IndexAtSource(e.OriginalSource as DependencyObject) ?? 0);
                };
                RetryButton.GotFocus += (_, _) => FocusRust(RustGrid);
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenCalendar(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            HeaderLine.Opacity = StripViewport.Opacity = Releases.Opacity = StateArea.Opacity = 0;
            HeaderLine.IsHitTestVisible = StripViewport.IsHitTestVisible = Releases.IsHitTestVisible = StateArea.IsHitTestVisible = false;
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustSlide = 0;
        }
        SendRust();
        SendRustDay();
        SendRustPicker();
    }

    private void KeepOutsideFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (_rust is null || args.OldFocusedElement is not DependencyObject old) return;
        if (!XamlFocusRouter.Within(old, this) && !XamlFocusRouter.Within(old, CalendarOverlays)) args.TryCancel();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        SyncRust();
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        if (_rust is not null && (XamlFocusRouter.Within(focused, HeaderLine) || XamlFocusRouter.Within(focused, DayStrip)))
            FocusRust(RustStrip);
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            Root.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        CloseRustPicker();
        if (_rustHost is null) return;
        var hadFocus = _rustHost.FocusState != FocusState.Unfocused;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustLife?.Cancel();
        _rustLife = null;
        _rustPictures.Clear();
        HeaderLine.Opacity = StripViewport.Opacity = Releases.Opacity = StateArea.Opacity = 1;
        HeaderLine.IsHitTestVisible = StripViewport.IsHitTestVisible = Releases.IsHitTestVisible = StateArea.IsHitTestVisible = true;
        if (hadFocus && _active) SelectedPill.Focus(FocusState.Programmatic);
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The header as the XAML page has it now (UpdateStrip's values), and the strip's slide since last time.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var ink = _accessibility.HighContrast ? _uiSettings.UIElementColor(UIElementType.WindowText) : _accentText.Color;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("month", _month.Text);
            json.WriteString("filter", _filterLabel.Text);
            json.WriteNumber("release_ink", (uint)ink.A << 24 | (uint)ink.R << 16 | (uint)ink.G << 8 | ink.B);
            json.WriteStartArray("days");
            foreach (var (date, opacity) in CalendarDayViewState.Strip(_selectedDay))
            {
                json.WriteStartObject();
                json.WriteString("weekday", CalendarLocale.Weekday(date, UiCulture));
                json.WriteString("number", CalendarLocale.Day(date, UiCulture));
                json.WriteBoolean("release", HasRelease(date));
                json.WriteBoolean("today", date == _today);
                json.WriteNumber("opacity", CalendarDayViewState.Contains(date) ? opacity : 0);
                json.WriteString("name", CalendarLocale.FullDate(date, UiCulture));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            var count = CalendarDayViewState.StripCount;
            var stripWidth = count * Tokens.CalendarDayWidth + (count - 1) * Tokens.GapSmall;
            json.WriteStartObject("places");
            Numbers(json, "line", Tokens.ContentLeft, Tokens.CalendarHeaderTop, Tokens.ContentRight);
            json.WriteNumber("max_button", Tokens.ContentWidth / 2 - Tokens.GapMedium);
            json.WriteNumber("pill", Tokens.TabHeight);
            Numbers(json, "strip", (Tokens.Platform.Width - stripWidth) / 2, Tokens.CalendarStripTop);
            Numbers(json, "day", Tokens.CalendarDayWidth, Tokens.CalendarDayHeight);
            json.WriteNumber("gap", Tokens.GapSmall);
            Numbers(json, "today", Tokens.CalendarTodayWidth, Tokens.CalendarTodayHeight, Tokens.CalendarTodayBottom);
            Numbers(json, "caret", Tokens.CalendarTriangleWidth, Tokens.CalendarTriangleHeight, Tokens.CalendarTriangleOffset);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        var slide = _rustSlide;
        _rustSlide = 0;
        var ms = _uiSettings.AnimationsEnabled ? (uint)RailView.ScrollDuration.TotalMilliseconds : 0;
        rust.SetCalendar(Encoding.UTF8.GetString(stream.ToArray()), slide, ms);

        static void Numbers(Utf8JsonWriter json, string name, params double[] values)
        {
            json.WriteStartArray(name);
            foreach (var value in values) json.WriteNumberValue(value);
            json.WriteEndArray();
        }
    }

    /// <summary>The selected day as the XAML page shows it now: its cards (with the art each one has so far), the loading
    /// tiles, the empty day or the error.</summary>
    private void SendRustDay()
    {
        if (_rust is not { } rust) return;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("key", $"{_selectedDay:O}|{_filter}");
            var state = StateArea.Visibility != Visibility.Visible ? "cards"
                : LoadError.Visibility == Visibility.Visible ? "error"
                : EmptyDay.Visibility == Visibility.Visible ? "empty" : "loading";
            json.WriteString("state", state);
            if (state == "empty")
            {
                var parts = CalendarLocale.Empty(UiCulture).Split("{date}", StringSplitOptions.None);
                json.WriteStartArray("empty");
                json.WriteStringValue(parts[0]);
                json.WriteStringValue(CalendarLocale.FullDate(_selectedDay, UiCulture));
                json.WriteStringValue(parts.Length > 1 ? parts[1] : string.Empty);
                json.WriteEndArray();
            }
            json.WriteString("error", ErrorLabel.Text);
            json.WriteString("retry", RetryButton.Content as string ?? string.Empty);
            json.WriteStartArray("cards");
            if (state == "cards")
                foreach (var card in _cards)
                {
                    json.WriteStartObject();
                    json.WriteString("id", card.Key);
                    json.WriteString("title", card.Title);
                    json.WriteString("caption", card.Subtitle);
                    json.WriteString("name", string.IsNullOrEmpty(card.Subtitle) ? card.Title : card.Title + ", " + card.Subtitle);
                    json.WriteStartObject("art");
                    switch (card.CalendarArtPending ? null : card.CalendarArt)
                    {
                        case { Kind: CalendarArtwork.ArtKind.Still or CalendarArtwork.ArtKind.Wide } art:
                            json.WriteString("kind", "cover");
                            json.WriteString("key", RustKey(art.Url));
                            break;
                        case { Kind: CalendarArtwork.ArtKind.Poster } art:
                            json.WriteString("kind", "poster");
                            json.WriteString("key", RustKey(art.Url));
                            break;
                        case { Kind: CalendarArtwork.ArtKind.Logo } art:
                            json.WriteString("kind", "title");
                            json.WriteString("logo", RustKey(art.Url));
                            if (art.PosterUrl is { } poster) json.WriteString("background", RustKey(poster));
                            break;
                        default:
                            json.WriteString("kind", "none");
                            break;
                    }
                    json.WriteEndObject();
                    json.WriteEndObject();
                }
            json.WriteEndArray();
            json.WriteStartObject("places");
            json.WriteNumber("top", Tokens.CalendarGridTop);
            json.WriteStartArray("lefts");
            foreach (var left in Tokens.Wide.LeftPositions) json.WriteNumberValue(left);
            json.WriteEndArray();
            json.WriteStartArray("card");
            json.WriteNumberValue(Tokens.Wide.Width);
            json.WriteNumberValue(Tokens.Wide.Height);
            json.WriteNumberValue(Tokens.CardRadius);
            json.WriteEndArray();
            json.WriteNumber("pitch", Tokens.CalendarGridPitch);
            json.WriteStartArray("area");
            json.WriteNumberValue(Tokens.CalendarGridTop);
            json.WriteNumberValue(Tokens.SafeBottom);
            json.WriteEndArray();
            json.WriteNumber("icon", Tokens.CalendarEmptyIconSize);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        rust.SetCalendarDay(Encoding.UTF8.GetString(stream.ToArray()));

        string RustKey(Uri uri)
        {
            _rustPictures[uri.AbsoluteUri] = uri;
            return uri.AbsoluteUri;
        }
    }

    /// <summary>A picture through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverRustPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (_rustPictures.GetValueOrDefault(key) is { } uri) path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust calendar picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.CalendarPicture(key, path);
    }

    /// <summary>Focus on the Rust page at <paramref name="at"/> (on the day: card <paramref name="card"/>), when it is open.</summary>
    private bool FocusRust(int at, int card = 0)
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        _rustAt = at;
        rust.FocusCalendar(at, card);
        FocusRetry.Until(host, () => !_active || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        if (_rustCardMenu?.KeyDown(e) == true) return;
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back (BK-1) takes the key, as from the XAML strip.
        }
    }

    private void OnRustEvent(DebugRustUi.CalendarEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case DebugRustUi.CalendarEventKind.Focus:
                _rustAt = first;
                _rustCard = first == RustGrid ? second : -1;
                _rustHost?.FocusChanged(second, text);
                if (first == RustGrid && second >= 0 && second < _cards.Count)
                    _memory.RememberRail(CalendarFocus.DayZone(_selectedDay), _cards[second].Key, second,
                        second % _grid.Columns, _grid.Slots, focused: true);
                break;
            case DebugRustUi.CalendarEventKind.Open:
                if (first >= 0 && first < _cards.Count) OpenRelease(_cards[first]);
                break;
            case DebugRustUi.CalendarEventKind.Retry:
                OnRetry(this, new RoutedEventArgs());
                break;
            case DebugRustUi.CalendarEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case DebugRustUi.CalendarEventKind.Chosen:
                // The XAML button's own Click: the picker or the filter menu opens, anchored on the invisible button.
                new ButtonAutomationPeer(first == RustMonth ? MonthButton : FilterButton).Invoke();
                break;
            case DebugRustUi.CalendarEventKind.Step:
                SelectDay(CalendarDayViewState.Move(_selectedDay, first), dwell: true);
                break;
            case DebugRustUi.CalendarEventKind.Enter:
                EnterGrid();
                break;
        }
    }

    private RustCardTarget? RustCalendarCardTarget()
    {
        if (_rustHost is null || _rustAt != RustGrid || _rustCard < 0 || _rustCard >= _cards.Count
            || Session.Client is not { } client) return null;
        var index = _rustCard;
        var view = _cards[index];
        var before = view.Card;
        return new RustCardTarget(
            before.ContentId,
            before.Flags,
            CardMenu.ForFlags(before.Flags),
            (updated, action) =>
            {
                view.UpdateCard((action == CardAction.Watched ? before.WithPlayed(updated.Played) : before) with { Flags = updated });
                SendRustDay();
            },
            () =>
            {
                view.UpdateCard(before);
                SendRustDay();
            },
            _rust?.FocusedArt(),
            async ct => (await client.Detail.GetAsync(before.ContentId).WaitAsync(ct)).Flags with { Played = before.Flags.Played },
            flags => CardMenu.ForFlags(flags));
    }
}
#endif
