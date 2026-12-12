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
/// button, the filter and the day strip) in a host over the page. The XAML header stays laid out, invisible, and keeps
/// every action: the month button and the filter are pressed through their XAML buttons (the picker and the menu
/// still open from them), and a day step or Down on the strip goes through SelectDay and EnterGrid. The day grid, the
/// empty and error states, the picker and the filter menu stay XAML.
/// </summary>
public sealed partial class CalendarPage
{
    private const int RustMonth = 0, RustFilter = 1, RustStrip = 2;
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustRedirectsHooked;
    /// <summary>How many days the selection moved since the header was last sent: the strip slides that far.</summary>
    private int _rustSlide;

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
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                Root.Children.Insert(Root.Children.IndexOf(DayContent) + 1, _rustHost);
            }
            if (!_rustRedirectsHooked)
            {
                // XAML focus that lands on the invisible header (the focus router, a closed picker or menu) moves to Rust.
                _rustRedirectsHooked = true;
                MonthButton.GotFocus += (_, _) => FocusRust(RustMonth);
                FilterButton.GotFocus += (_, _) => FocusRust(RustFilter);
                DayStrip.GotFocus += (_, _) => FocusRust(RustStrip);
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
            HeaderLine.Opacity = StripViewport.Opacity = 0;
            HeaderLine.IsHitTestVisible = StripViewport.IsHitTestVisible = false;
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustSlide = 0;
        }
        SendRust();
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
        HeaderLine.Opacity = StripViewport.Opacity = 1;
        HeaderLine.IsHitTestVisible = StripViewport.IsHitTestVisible = true;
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

    /// <summary>Focus on the Rust header at <paramref name="at"/>, when it is open.</summary>
    private bool FocusRust(int at)
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        _rustAt = at;
        rust.FocusCalendar(at);
        FocusRetry.Until(host, () => !_active || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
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
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            // LeaveBack: the shell's Back (BK-1) takes the key, as from the XAML strip.
        }
    }

    private void OnRustEvent(DebugRustUi.CalendarEventKind kind, int first, string text)
    {
        if (!_active || _rust is null) return;
        switch (kind)
        {
            case DebugRustUi.CalendarEventKind.Focus:
                _rustAt = first;
                _rustHost?.FocusChanged(-1, text);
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
}
#endif
