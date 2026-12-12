#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Windows.ApplicationModel;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-signin` (DebugRustSignIn): native/bale-ui draws the server page (the title, the lead line,
/// the error and HTTP hint, Connect and Advanced, the nearby servers) and the phone card in a host over the page. The
/// address box stays XAML, moved onto the place Rust leaves for it; the rest of the XAML page stays built, invisible,
/// and keeps every action. Advanced open, the sign-in page and the dialogs are XAML as before.
/// </summary>
public sealed partial class MainPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    // What each Rust item is: the XAML control (or button row) it stands for, null for text.
    private readonly List<object?> _rustItems = [];
    private readonly TranslateTransform _rustFieldShift = new();
    private Windows.Foundation.Rect? _rustFieldPlace;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustOpen => _rust is not null;

    private Button[] ServerButtons => [ConnectButton, AdvancedButton];

    /// <summary>Opens or closes the Rust page as the switch and the page are now, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustSignIn.Enabled || !_active || ServerPanel.Visibility != Visibility.Visible
            || AdvancedPanel.Visibility == Visibility.Visible)
        {
            CloseRust();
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
                    Title = "Connect to your server",
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // Under the address box's layout root (AuthLayout comes after it), the top bar and the dialogs.
                PageRoot.Children.Insert(PageRoot.Children.IndexOf(AuthLayout), _rustHost);
                ServerCopy.LayoutUpdated += (_, _) => PlaceRustField();
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenSignIn(compositor, _rustContainer, (float)PageRoot.ActualWidth, (float)PageRoot.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            ShowXaml(false);
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void CloseRust()
    {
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
        _rustItems.Clear();
        _rustFieldPlace = null;
        ShowXaml(true);
        // Focus that was on the Rust page goes to its XAML twin (Advanced opening keeps focus on Advanced).
        if (hadFocus && _active && ServerPanel.Visibility == Visibility.Visible && _rustFocus is { } twin)
            twin.Focus(FocusState.Programmatic);
    }

    /// <summary>The XAML server page shows (Rust closed) or stays laid out but invisible, but for the address box.</summary>
    private void ShowXaml(bool show)
    {
        foreach (var child in ServerCopy.Children)
            if (!ReferenceEquals(child, ServerField)) child.Opacity = show ? 1 : 0;
        Card.Opacity = show ? 1 : 0;
        ServerField.RenderTransform = show ? null : _rustFieldShift;
        _rustFieldShift.X = _rustFieldShift.Y = 0;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page as the XAML page has it now: its visible copy, the address box, the buttons and nearby rows.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        _rustItems.Clear();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("items");
            void Item(string kind, string gap, object? control, Action<Utf8JsonWriter>? more = null)
            {
                json.WriteStartObject();
                json.WriteString("kind", kind);
                json.WriteString("gap", gap);
                more?.Invoke(json);
                json.WriteEndObject();
                _rustItems.Add(control);
            }
            void Text(TextBlock block, string ink, string gap)
            {
                if (block.Visibility == Visibility.Visible && !string.IsNullOrEmpty(block.Text))
                    Item("text", gap, null, j => { j.WriteString("text", block.Text); j.WriteString("ink", ink); });
            }
            Item("title", "", null, j => j.WriteString("text", ServerTitle.Text));
            Text(ServerLead, "secondary", "s");
            Item("field", "l", ServerBox, j => j.WriteString("name", ServerBox.PlaceholderText));
            Text(ServerError, "destructive", "s");
            Text(ServerSecurityHint, "quaternary", "s");
            Item("buttons", "l", ServerActions, j =>
            {
                j.WriteStartArray("buttons");
                foreach (var button in ServerButtons)
                {
                    j.WriteStartObject();
                    // PillButton.Labelled moved the label into its own text block; the button's name keeps it.
                    j.WriteString("label", AutomationProperties.GetName(button));
                    if (button == ConnectButton) j.WriteBoolean("ready", !_connecting && !string.IsNullOrWhiteSpace(ServerBox.Text));
                    j.WriteEndObject();
                }
                j.WriteEndArray();
            });
            if (NearbyPanel.Visibility == Visibility.Visible)
            {
                Item("header", "l", null, j => j.WriteString("text", NearbyTitle.Text));
                for (var i = 0; i < _nearby.Count; i++)
                {
                    var row = i == 0 ? NearbyFirst : NearbySecond;
                    var (name, value) = (_nearbyNames[i].Text, _nearbyAddresses[i].Text);
                    Item("row", "s", row, j => { j.WriteString("name", name); j.WriteString("value", value); });
                }
            }
            json.WriteEndArray();
            json.WriteStartObject("card");
            json.WriteString("title", PhoneTitle.Text);
            json.WriteString("text", PhoneText.Text);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        rust.SetSignIn(Encoding.UTF8.GetString(stream.ToArray()));
    }

    // The XAML control focus stands for on the Rust page.
    private Control? _rustFocus;

    private (int Item, int Index)? RustPlace(Control control)
    {
        for (var k = 0; k < _rustItems.Count; k++)
        {
            if (ReferenceEquals(_rustItems[k], control)) return (k, 0);
            if (ReferenceEquals(_rustItems[k], ServerActions) && Array.IndexOf(ServerButtons, control) is var j and >= 0) return (k, j);
        }
        return null;
    }

    private Control? RustControl(int item, int index) =>
        _rustItems.ElementAtOrDefault(item) switch
        {
            FlowRow row when ReferenceEquals(row, ServerActions) => ServerButtons.ElementAtOrDefault(index),
            Control control => control,
            _ => null,
        };

    /// <summary>
    /// Focus that lands on an invisible XAML control while the Rust page is open (a restored opener, Connect after an
    /// error) moves to the same control on the Rust page. Called from the server panel's GotFocus.
    /// </summary>
    private void RedirectRustFocus()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        if (FocusManager.GetFocusedElement() is not Control control || ReferenceEquals(control, ServerBox)) return;
        if (RustPlace(control) is not { } place) return;
        _rustFocus = control;
        rust.FocusSignIn(place.Item, place.Index);
        host.Focus(FocusState.Programmatic);
    }

    /// <summary>RestoreFocus's way while the Rust page is open: the address box, as on the XAML page.</summary>
    private bool FocusRust()
    {
        if (_rust is not { } rust) return false;
        if (RustPlace(ServerBox) is { } place) rust.FocusSignIn(place.Item, place.Index);
        _rustFocus = ServerBox;
        FocusRetry.Until(ServerPanel, () => !_active || HttpPrompt.IsOpen || ServerPanel.Visibility != Visibility.Visible
            || ServerBox.Focus(FocusState.Programmatic));
        return true;
    }

    /// <summary>OnAuthPreviewKeyDown's first step: arrows in the address box move on the Rust page.</summary>
    private bool RustFieldKey(KeyRoutedEventArgs args)
    {
        if (_rust is not { } rust || !ReferenceEquals(FocusManager.GetFocusedElement(), ServerBox) || _keyboard.IsVisible) return false;
        if (SettingsInput.VerticalStep(args.Key) == 0 && SettingsInput.HorizontalStep(args.Key) == 0) return false;
        args.Handled = true;
        if (rust.Key(args.OriginalKey, down: true, args.KeyStatus.WasKeyDown) == DebugRustUi.KeyReply.LeaveUp)
            BackBar.FocusFrom(ServerBox);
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
                BackBar.FocusFrom(_rustHost!);
                e.Handled = true;
                break;
            // LeaveBack: the page's own Back (OnBack) takes the key.
        }
    }

    private void OnRustEvent(DebugRustUi.SignInEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null) return;
        var control = RustControl(first, second);
        switch (kind)
        {
            case DebugRustUi.SignInEventKind.Field:
                using (var place = JsonDocument.Parse(text))
                {
                    var r = place.RootElement.EnumerateArray().Select(v => v.GetDouble()).ToArray();
                    _rustFieldPlace = new Windows.Foundation.Rect(r[0], r[1], r[2], r[3]);
                }
                PlaceRustField();
                break;
            case DebugRustUi.SignInEventKind.Focus:
                _rustFocus = control;
                if (ReferenceEquals(control, ServerBox)) ServerBox.Focus(FocusState.Programmatic);
                else
                {
                    if (_rustHost is { FocusState: FocusState.Unfocused } host) host.Focus(FocusState.Programmatic);
                    _rustHost?.FocusChanged(-1, text);
                }
                break;
            case DebugRustUi.SignInEventKind.Chosen:
                if (HttpPrompt.IsOpen || LeavePromptHost.IsOpen) return;
                _rustFocus = control;
                if (ReferenceEquals(control, ServerBox))
                {
                    ServerBox.Focus(FocusState.Programmatic);
                    if (!_connecting) _keyboard.Show();
                }
                else if (ReferenceEquals(control, ConnectButton)) OnConnectClick(ConnectButton, new RoutedEventArgs());
                else if (ReferenceEquals(control, AdvancedButton))
                {
                    OnAdvancedClick(AdvancedButton, new RoutedEventArgs());
                    SyncRust();
                }
                else if (control is Button row && (row == NearbyFirst || row == NearbySecond)) OnNearbyClick(row, new RoutedEventArgs());
                break;
        }
    }

    /// <summary>Moves the address box from its XAML place onto the place the Rust page left for it.</summary>
    private void PlaceRustField()
    {
        if (_rust is null || _rustHost is null || _rustFieldPlace is not { } place || ServerField.ActualWidth <= 0) return;
        var at = ServerField.TransformToVisual(_rustHost).TransformPoint(new Windows.Foundation.Point(0, 0));
        double x = place.X - (at.X - _rustFieldShift.X), y = place.Y - (at.Y - _rustFieldShift.Y);
        if (Math.Abs(x - _rustFieldShift.X) > 0.5) _rustFieldShift.X = x;
        if (Math.Abs(y - _rustFieldShift.Y) > 0.5) _rustFieldShift.Y = y;
    }
}
#endif
