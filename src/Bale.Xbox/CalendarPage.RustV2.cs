using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// native/bale-ui draws the Calendar's header (the month button, the filter and the day strip) and the selected day
/// under it (the release cards with the art CalendarArtwork chose, the loading tiles, the empty day, the error with
/// Retry) in Host and moves its own focus. The page keeps the data and the actions: the month button opens the picker,
/// the filter opens the shared menu at the button's place, a day step or Down on the strip goes through SelectDay and
/// EnterGrid, a card opens through OpenRelease and Retry through OnRetry. A failed open shows ST-6 (RustPageFailure).
/// </summary>
public sealed partial class CalendarPage
{
    private const int RustMonth = 0, RustFilter = 1, RustStrip = 2;
    private const int RustGrid = 3;
    private RustPageFailure _failure = null!;
    private RustCardMenuHost? _rustCardMenu;
    private int _rustCard = -1;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustEventsAttached;
    /// <summary>How many days the selection moved since the header was last sent: the strip slides that far.</summary>
    private int _rustSlide;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>Whether <paramref name="source"/> is the Rust header: its keys are its own, not the focus router's.</summary>
    internal bool RustOwnsFocus(DependencyObject? source) => _rust is not null && ReferenceEquals(source, Host);

    /// <summary>Whether the Rust header has focus on its strip (LB/RB jump a week from there).</summary>
    private bool RustStripFocused => _rust is not null && Host.FocusState != FocusState.Unfocused
        && _rustAt == RustStrip;

    private int _rustAt = RustStrip;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, () =>
        {
            SyncRust();
            FocusContent();
        });
        Host.Title = "Calendar";
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rustCardMenu?.KeyUp(e) == true) return;
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _rustCardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, RustCalendarCardTarget);
    }

    /// <summary>Opens or closes the Rust page as the page is now, then sends it.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active)
        {
            CloseRust();
            return;
        }
        if (_failure.IsShown) return;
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
            Host.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            var container = _rustContainer;
            _rust = RustPageFailure.Open(() => RustUi.OpenCalendar(compositor, container, (float)Root.ActualWidth,
                (float)Root.ActualHeight, PixelScale, OnRustEvent));
            if (_rust is null)
            {
                CloseRust();
                _failure.Show();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustEventsAttached = true;
            _rustSlide = 0;
        }
        SendRust();
        SendRustDay();
        SendRustPicker();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        SyncRust();
        // Focus the page when it had focus (or the shell gave it focus) before it had a size.
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        if (focused is not null && XamlFocusRouter.Within(focused, this)) FocusContent();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            Root.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
        ClosePicker(restore: false);
        CloseRustPicker();
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        Host.Clear();
        Host.Visibility = Visibility.Collapsed;
        _rustLife?.Cancel();
        _rustLife?.Dispose();
        _rustLife = null;
        _rustPictures.Clear();
        _rustCard = -1;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The header as the page has it now (UpdateStrip's values), and the strip's slide since last time.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var ink = ReleaseInk();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("month", _month);
            json.WriteString("filter", _filterLabel);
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

    /// <summary>The selected day as the page has it now: its cards (with the art each one has so far), the loading
    /// tiles, the empty day or the error.</summary>
    private void SendRustDay()
    {
        if (_rust is not { } rust) return;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("key", $"{_selectedDay:O}|{_filter}");
            var state = _dayState switch
            {
                DayState.Cards => "cards",
                DayState.Error => "error",
                DayState.Empty => "empty",
                _ => "loading",
            };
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
            json.WriteString("error", _errorText);
            json.WriteString("retry", CalendarLocale.Retry(UiCulture));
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
                    switch (card.ArtPending ? null : card.Art)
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
    private async Task DeliverRustPictureAsync(RustUi rust, string key, CancellationToken cancellation)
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
        if (_rust is not { } rust) return false;
        var host = Host;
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
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back (BK-1) takes the key, as from the XAML strip.
        }
    }

    private void OnRustEvent(RustUi.CalendarEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case RustUi.CalendarEventKind.Focus:
                _rustAt = first;
                _rustCard = first == RustGrid ? second : -1;
                Host.FocusChanged(second, text);
                if (first == RustGrid && second >= 0 && second < _cards.Count)
                    _memory.RememberRail(CalendarFocus.DayZone(_selectedDay), _cards[second].Key, second,
                        second % Columns, Slots, focused: true);
                break;
            case RustUi.CalendarEventKind.Open:
                if (first >= 0 && first < _cards.Count) OpenRelease(_cards[first]);
                break;
            case RustUi.CalendarEventKind.Retry:
                OnRetry();
                break;
            case RustUi.CalendarEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case RustUi.CalendarEventKind.Chosen:
                // The month button opens the picker; the filter opens the menu at the button's rect (view pixels).
                if (first == RustMonth) OpenPicker();
                else if (ParseRect(text) is { } button) OpenFilter(button);
                break;
            case RustUi.CalendarEventKind.Step:
                SelectDay(CalendarDayViewState.Move(_selectedDay, first), dwell: true);
                break;
            case RustUi.CalendarEventKind.Enter:
                EnterGrid();
                break;
        }
    }

    private RustCardTarget? RustCalendarCardTarget()
    {
        if (_rustAt != RustGrid || _rustCard < 0 || _rustCard >= _cards.Count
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

    /// <summary>"x,y,w,h" from a Chosen event, in view pixels; null when it does not parse.</summary>
    private static Rect? ParseRect(string text)
    {
        var parts = text.Split(',');
        if (parts.Length != 4) return null;
        var values = new double[4];
        for (int i = 0; i < 4; i++)
            if (!double.TryParse(parts[i], NumberStyles.Float, CultureInfo.InvariantCulture, out values[i])) return null;
        return new Rect(values[0], values[1], values[2], values[3]);
    }
}
