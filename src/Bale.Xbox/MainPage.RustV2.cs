using System.Text;
using System.Text.Json;
using Windows.ApplicationModel;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-signin` (RustSignInSwitch): native/bale-ui draws the server page (the title, the lead line,
/// the error and HTTP hint, Connect and Advanced, the nearby servers, the phone card) and the password page (the
/// notices, the title and lines, the show-password button, the errors and hints, the buttons) in a host over the page.
/// Rust also draws and edits the text fields (RustTextFields) where it leaves room for them; the XAML text boxes stay as
/// their invisible twins, moved onto those places, and keep the text. The rest of the XAML page stays built,
/// invisible, and keeps every action. Advanced open, the code page, the code card and the dialogs are XAML as before.
/// </summary>
public sealed partial class MainPage
{
    private enum RustPage { None, Server, Password, Code }

    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private RustSurface? _rustPairingStatus;
    private RustTextFields? _rustFields;

#if DEBUG_SERVER
    internal string DebugRustPairingStatus => RustSurface.DebugLine("pairing_status", _rustPairingStatus, PairingStatus.Text);
#endif
    private RustPage _rustPage;
    // What each Rust item is: the XAML control (a field, a row) or button row it stands for, null for text.
    private readonly List<object?> _rustItems = [];
    // Each field's place on the Rust page and the shift that moves its XAML host there.
    private readonly Dictionary<Grid, Windows.Foundation.Rect> _rustFieldPlaces = [];
    private readonly Dictionary<Grid, TranslateTransform> _rustFieldShifts = [];
    // The XAML control focus stands for on the Rust page.
    private Control? _rustFocus;
    private bool _rustWatching, _rustQueued;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustOpen => _rust is not null;

    private Grid? FieldHost(object? control) =>
        control == (object)ServerBox ? ServerField
        : control == (object)UsernameBox ? UsernameField
        : control == (object)PasswordInput ? PasswordField
        : null;

    private Grid[] FieldHosts => _rustPage switch
    {
        RustPage.Server => [ServerField],
        RustPage.Password => [UsernameField, PasswordField],
        _ => [],
    };

    private RustPage WantedRustPage =>
        !RustSignInSwitch.Enabled || !_active ? RustPage.None
        : ServerPanel.Visibility == Visibility.Visible ? AdvancedPanel.Visibility == Visibility.Visible ? RustPage.None : RustPage.Server
        : PasswordOpen ? RustPage.Password
        : CodePanel.Visibility == Visibility.Visible ? RustPage.Code
        : RustPage.None;

    /// <summary>Opens, switches or closes the Rust page as the switch and the page are now, then sends the page.</summary>
    private void SyncRust()
    {
        WatchRust();
        if (_rust is { IsOpen: false }) CloseRust();
        var wanted = WantedRustPage;
        if (wanted != _rustPage) CloseRust();
        if (wanted == RustPage.None) return;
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
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) =>
                {
                    _rust?.SetFocused(true);
                    ActivateRustFocus();
                };
                _rustHost.LostFocus += (_, _) =>
                {
                    _rust?.SetFocused(false);
                    // Focus left the Rust page (the top bar, a dialog): no field types, and the keyboard closes.
                    if (_rustHost.FocusState == FocusState.Unfocused) _rustFields?.Focus(null);
                };
                // Under the text boxes' layout root (AuthLayout comes after it), the top bar and the dialogs.
                PageRoot.Children.Insert(PageRoot.Children.IndexOf(AuthLayout), _rustHost);
                _rustFields = MakeRustFields(_rustHost);
                _keyboard.Typing = () => _rustFields?.Active?.Twin;
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = RustUi.OpenSignIn(compositor, _rustContainer, (float)PageRoot.ActualWidth, (float)PageRoot.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            _rustPage = wanted;
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            ShowXaml(false);
            _rustFields?.Attach(_rust);
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            // A text box that kept focus from the XAML page (the page before was XAML) hands it to its Rust field.
            if (FocusManager.GetFocusedElement() is Control focused && _rustFields?.Find(focused) is not null)
                _rustFields.TryFocus(focused);
            else ActivateRustFocus();
            ServerCopy.LayoutUpdated += OnRustLayoutUpdated;
            CodeCopy.LayoutUpdated += OnRustLayoutUpdated;
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
        if (CodeCard.Visibility == Visibility.Visible && Card.Visibility == Visibility.Visible)
            (_rustPairingStatus ??= new RustSurface(PairingStatus, before: TopBar)).Show();
        else
            _rustPairingStatus?.Dispose();
    }

    private void OnRustLayoutUpdated(object? sender, object e) => PlaceRustFields();

    private void CloseRust()
    {
        _rustPairingStatus?.Dispose();
        if (_rustHost is null) return;
        var hadFocus = _rustHost.FocusState != FocusState.Unfocused;
        ServerCopy.LayoutUpdated -= OnRustLayoutUpdated;
        CodeCopy.LayoutUpdated -= OnRustLayoutUpdated;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        _rustFields?.Detach();
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        ShowXaml(true);
        _rustPage = RustPage.None;
        _rustItems.Clear();
        _rustFieldPlaces.Clear();
        _rustTop = null;
        // Focus that was on the Rust page goes to its XAML twin (Advanced opening keeps focus on Advanced).
        if (hadFocus && _active && _rustFocus is { Visibility: Visibility.Visible } twin)
            twin.Focus(FocusState.Programmatic);
    }

    /// <summary>The XAML page shows (Rust closed) or stays laid out but invisible, but for its text boxes.</summary>
    private void ShowXaml(bool show)
    {
        if (_rustPage == RustPage.None) return;
        var hosts = FieldHosts;
        void Walk(Panel panel)
        {
            foreach (var child in panel.Children)
            {
                if (child is Grid grid && hosts.Contains(grid))
                {
                    if (!_rustFieldShifts.TryGetValue(grid, out var shift)) _rustFieldShifts[grid] = shift = new TranslateTransform();
                    shift.X = shift.Y = 0;
                    grid.RenderTransform = show ? null : shift;
                    // Rust draws the field there: its pill, ring and icon here stay invisible with the text box.
                    grid.Opacity = show ? 1 : 0;
                }
                else if (child is Panel inner && hosts.Any(host => IsInside(host, inner))) Walk(inner);
                else child.Opacity = show ? 1 : 0;
            }
        }
        Walk(_rustPage == RustPage.Server ? ServerCopy : CodeCopy);
        // The phone card is Rust's; the code card stays XAML.
        if (_rustPage == RustPage.Server) Card.Opacity = show ? 1 : 0;

        static bool IsInside(DependencyObject element, DependencyObject panel)
        {
            for (var at = element; at is not null; at = VisualTreeHelper.GetParent(at))
                if (ReferenceEquals(at, panel)) return true;
            return false;
        }
    }

    /// <summary>Sends the page again, once, after the XAML page changed what it shows (an error, a hint, a name).</summary>
    private void WatchRust()
    {
        if (_rustWatching) return;
        _rustWatching = true;
        void Queue(DependencyObject sender, DependencyProperty property)
        {
            if (_rustQueued || _rust is null) return;
            _rustQueued = true;
            _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                _rustQueued = false;
                SyncRust();
            });
        }
        foreach (var text in new[] { ServerError, ServerSecurityHint, PasswordError, ProviderHint, SignInTitle, SignInInstructions, SessionNoticeText })
            text.RegisterPropertyChangedCallback(TextBlock.TextProperty, Queue);
        foreach (var element in new UIElement[] { ServerError, ServerSecurityHint, PasswordError, ProviderHint, SessionNotice, SecurityNotice,
            NearbyPanel, AdvancedPanel, ServerPanel, CodePanel, PasswordPanel, Card, CodeCard, PhoneHint, NewCodeButton, PasswordButton, SignInButton, ChangeServerButton })
            element.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, Queue);
        foreach (var button in new[] { RevealButton, SignInButton, NewCodeButton, ConnectButton })
            button.RegisterPropertyChangedCallback(AutomationProperties.NameProperty, Queue);
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private static Button[] Visible(Panel row) => row.Children.OfType<Button>().Where(b => b.Visibility == Visibility.Visible).ToArray();

    /// <summary>Whether a button can act now (MainPage.UpdateReady): the others are drawn at 40%.</summary>
    private bool RustReady(Button button) =>
        button == ConnectButton ? !_connecting && !string.IsNullOrWhiteSpace(ServerBox.Text)
        : button == SignInButton ? _options.PasswordAvailable && Bale.Core.Auth.AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy)
        : button != NewCodeButton || !_passwordBusy;

    /// <summary>The page as the XAML page has it now: its visible copy, the text boxes, the buttons and rows.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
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
            void Buttons(Panel row, string gap, Button? entry = null)
            {
                var buttons = Visible(row);
                Item("buttons", gap, row, j =>
                {
                    if (entry is not null && Array.IndexOf(buttons, entry) is var at and >= 0) j.WriteNumber("entry", at);
                    j.WriteStartArray("buttons");
                    foreach (var button in buttons)
                    {
                        j.WriteStartObject();
                        // PillButton.Labelled moved the label into its own text block; the button's name keeps it.
                        j.WriteString("label", AutomationProperties.GetName(button));
                        j.WriteBoolean("ready", RustReady(button));
                        j.WriteEndObject();
                    }
                    j.WriteEndArray();
                });
            }

            if (_rustPage == RustPage.Server)
            {
                host.Title = ServerTitle.Text;
                Item("title", "", null, j => j.WriteString("text", ServerTitle.Text));
                Text(ServerLead, "secondary", "s");
                Item("field", "l", ServerBox, j => j.WriteString("name", ServerBox.PlaceholderText));
                Text(ServerError, "destructive", "s");
                Text(ServerSecurityHint, "quaternary", "s");
                Buttons(ServerActions, "l");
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
            }
            else
            {
                host.Title = SignInTitle.Text;
                var gap = "";
                if (SessionNotice.Visibility == Visibility.Visible)
                {
                    Item("notice", gap, null, j => j.WriteString("text", SessionNoticeText.Text));
                    gap = "s";
                }
                if (SecurityNotice.Visibility == Visibility.Visible)
                {
                    Item("notice", gap, null, j => { j.WriteString("text", ServerAddressText.Text); j.WriteString("alert", NotEncryptedText.Text); });
                    gap = "s";
                }
                Item("title", gap, null, j => j.WriteString("text", SignInTitle.Text));
                Text(SignInInstructions, "secondary", "s");
                Text(PhoneHint, "quaternary", "s");
                if (_rustPage == RustPage.Code)
                {
                    // The code page: the buttons L under the copy; the code card beside it stays XAML.
                    Buttons(SignInActions, "l");
                    goto done;
                }
                Item("field", "l", UsernameBox, j => j.WriteString("name", UsernameBox.PlaceholderText));
                var revealed = PasswordInput.PasswordRevealMode == PasswordRevealMode.Visible;
                Item("field", "s", PasswordInput, j =>
                {
                    j.WriteString("name", PasswordInput.PlaceholderText);
                    j.WriteString("width", "password");
                    // MainPage.Entry: a move into the row lands on the password, never the button beside it.
                    j.WriteNumber("entry", 0);
                    j.WriteStartObject("button");
                    j.WriteString("icon", revealed ? "eye-off" : "eye");
                    j.WriteString("name", AutomationProperties.GetName(RevealButton));
                    j.WriteEndObject();
                });
                Text(PasswordError, "destructive", "s");
                Text(ProviderHint, "quaternary", "s");
                Buttons(SignInActions, "l", SignInButton);
            }
        done:
            json.WriteEndArray();
            // Where the XAML copy starts: the same centring (and keyboard scroll) as the XAML page.
            if (RustColumnTop() is { } top) json.WriteNumber("top", top);
            if (_rustPage == RustPage.Server)
            {
                json.WriteStartObject("card");
                json.WriteString("title", PhoneTitle.Text);
                json.WriteString("text", PhoneText.Text);
                json.WriteEndObject();
            }
            json.WriteEndObject();
        }
        rust.SetSignIn(Encoding.UTF8.GetString(stream.ToArray()));
        // Enabled, Select opening the keyboard and the reveal follow the page.
        _rustFields?.Sync();
    }

    /// <summary>
    /// The sign-in fields as Rust draws them (ui-pages.md B.2 item 9; SkylineAuthFieldStyle and PillChrome.Field): the
    /// address (no icon, URL keyboard), Username (`user`), Password (`lock`). Left and Right move the caret only while
    /// the keyboard is up, as OnAuthPreviewKeyDown left them to the text box; otherwise they move on the page.
    /// </summary>
    private RustTextFields MakeRustFields(RustGridHost host)
    {
        var fields = new RustTextFields(host);
        bool Opens() => !_connecting && !_passwordBusy;
        fields.Add(new RustTextFields.Field { Id = "server", Twin = ServerBox, Scope = "url", Caret = "keyboard", Opens = Opens });
        fields.Add(new RustTextFields.Field { Id = "username", Twin = UsernameBox, Icon = "user", Scope = "name", Caret = "keyboard", Opens = Opens });
        fields.Add(new RustTextFields.Field { Id = "password", Twin = PasswordInput, Icon = "lock", Scope = "password", Caret = "keyboard", Opens = Opens });
        fields.Activating += field =>
        {
            // Focus asked for on a text box (RestoreFocus, an error, Enter from Username): the same field on the Rust page.
            if (_rust is { } rust && RustPlace(field.Twin) is { } place) rust.FocusSignIn(place.Item, place.Index);
            _rustFocus = field.Twin;
            fields.Focus(field);
        };
        // OnAuthPreviewKeyDown's Enter with the keyboard up: Username goes on to Password, Password signs in when it
        // can, the address connects.
        fields.Submitted += field =>
        {
            if (ReferenceEquals(field.Twin, UsernameBox))
            {
                _keyboard.Hide();
                FocusTwin(PasswordInput);
            }
            else if (ReferenceEquals(field.Twin, PasswordInput))
            {
                if (Bale.Core.Auth.AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy))
                    OnSignInClick(PasswordInput, new RoutedEventArgs());
            }
            else OnConnectClick(ServerBox, new RoutedEventArgs());
        };
        return fields;
    }

    /// <summary>A text box's focus: the Rust field while Rust draws it, else the text box itself.</summary>
    private bool FocusTwin(Control twin) => _rustFields?.TryFocus(twin) ?? twin.Focus(FocusState.Programmatic);

    private (int Item, int Index)? RustPlace(Control control)
    {
        for (var k = 0; k < _rustItems.Count; k++)
        {
            if (ReferenceEquals(_rustItems[k], control)) return (k, 0);
            if (_rustItems[k] == (object)PasswordInput && control == RevealButton) return (k, 1);
            if (_rustItems[k] is Panel row and not Grid && control is Button button && Array.IndexOf(Visible(row), button) is var j and >= 0)
                return (k, j);
        }
        return null;
    }

    private Control? RustControl(int item, int index) =>
        _rustItems.ElementAtOrDefault(item) switch
        {
            PasswordBox when index == 1 => RevealButton,
            Control control => control,
            Panel row => Visible(row).ElementAtOrDefault(index),
            _ => null,
        };

    /// <summary>
    /// Focus that lands on an invisible XAML control while the Rust page is open (a restored opener, Connect after an
    /// error) moves to the same control on the Rust page. Called from the panels' GotFocus.
    /// </summary>
    private void RedirectRustFocus()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        if (FocusManager.GetFocusedElement() is not Control control || FieldHost(control) is not null) return;
        if (RustPlace(control) is not { } place) return;
        _rustFocus = control;
        rust.FocusSignIn(place.Item, place.Index);
        host.Focus(FocusState.Programmatic);
    }

    /// <summary>
    /// The host has focus and Rust's focus is on a field (the page opened there, or focus came back to the host):
    /// typing goes to that field. Rust's Focus event only says when its focus moves, so the first field needs this.
    /// </summary>
    private void ActivateRustFocus()
    {
        if (_rust is null || _rustFields is not { Active: null } fields || _rustHost is not { } host
            || host.FocusState == FocusState.Unfocused || _rustFocus is not { } control || FieldHost(control) is null) return;
        fields.Focus(fields.Find(control));
    }

    /// <summary>RestoreFocus's way while the Rust page is open: the first text box, as on the XAML page.</summary>
    private bool FocusRust()
    {
        SyncRust();
        // The code page keeps FocusActions: its primary button's focus is moved onto the Rust page (RedirectRustFocus).
        if (_rust is not { } rust || _rustPage == RustPage.Code) return false;
        var (field, panel) = _rustPage == RustPage.Server ? ((Control)ServerBox, (FrameworkElement)ServerPanel) : (UsernameBox, CodePanel);
        if (RustPlace(field) is { } place) rust.FocusSignIn(place.Item, place.Index);
        _rustFocus = field;
        ActivateRustFocus();
        FocusRetry.Until(panel, () => !_active || HttpPrompt.IsOpen || panel.Visibility != Visibility.Visible
            || FocusTwin(field));
        return true;
    }

    /// <summary>OnAuthPreviewKeyDown's first step: arrows in a text box move on the Rust page.</summary>
    private bool RustFieldKey(KeyRoutedEventArgs args)
    {
        if (_rust is not { } rust || _keyboard.IsVisible || FocusManager.GetFocusedElement() is not Control field
            || FieldHost(field) is null) return false;
        if (SettingsInput.VerticalStep(args.Key) == 0 && SettingsInput.HorizontalStep(args.Key) == 0) return false;
        args.Handled = true;
        if (rust.Key(args.OriginalKey, down: true, args.KeyStatus.WasKeyDown) == RustUi.KeyReply.LeaveUp)
            BackBar.FocusFrom(field);
        return true;
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(_rustHost!);
                e.Handled = true;
                break;
            // LeaveBack: the page's own Back (OnBack) takes the key.
        }
    }

    private void OnRustEvent(RustUi.SignInEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null) return;
        var control = RustControl(first, second);
        switch (kind)
        {
            case RustUi.SignInEventKind.Field:
                if (FieldHost(_rustItems.ElementAtOrDefault(first)) is not { } fieldHost) return;
                using (var place = JsonDocument.Parse(text))
                {
                    var r = place.RootElement.EnumerateArray().Select(v => v.GetDouble()).ToArray();
                    _rustFieldPlaces[fieldHost] = new Windows.Foundation.Rect(r[0], r[1], r[2], r[3]);
                }
                PlaceRustFields();
                break;
            case RustUi.SignInEventKind.Focus:
                _rustFocus = control;
                if (FieldHost(control) is not null)
                {
                    // Rust's focus reached a field: typing goes there; the host keeps focus.
                    if (_rustHost is { FocusState: FocusState.Unfocused } focusHost && !HttpPrompt.IsOpen && !LeavePromptHost.IsOpen)
                        focusHost.Focus(FocusState.Programmatic);
                    _rustFields?.Focus(_rustFields.Find(control!));
                }
                else
                {
                    _rustFields?.Focus(null);
                    if (_rustHost is { FocusState: FocusState.Unfocused } host && !HttpPrompt.IsOpen && !LeavePromptHost.IsOpen)
                        host.Focus(FocusState.Programmatic);
                    _rustHost?.FocusChanged(-1, text);
                }
                break;
            case RustUi.SignInEventKind.Chosen:
                if (HttpPrompt.IsOpen || LeavePromptHost.IsOpen || control is null) return;
                _rustFocus = control;
                if (FieldHost(control) is not null && control is not null)
                {
                    // Select reaches the page only when the field can't open the keyboard (connecting, busy).
                    FocusTwin(control);
                    if (!_connecting && !_passwordBusy) _rustFields?.ShowKeyboard();
                }
                else if (control is Button button && button.IsEnabled)
                {
                    // The button's own Click, as a press on the XAML page would raise it.
                    new ButtonAutomationPeer(button).Invoke();
                    SyncRust();
                }
                break;
        }
    }

    private double? _rustTop;

    /// <summary>The XAML copy's first line, in the host's units (null before layout).</summary>
    private double? RustColumnTop()
    {
        var copy = _rustPage == RustPage.Server ? ServerCopy : CodeCopy;
        if (_rustHost is null || copy.ActualHeight <= 0) return null;
        // The title's own top: the XAML column keeps space above it that the Rust items don't carry.
        TextBlock title = _rustPage == RustPage.Server ? ServerTitle : SignInTitle;
        _rustTop = Math.Round(title.TransformToVisual(_rustHost).TransformPoint(new Windows.Foundation.Point(0, 0)).Y, 2);
        return _rustTop;
    }

    /// <summary>Moves each text box from its XAML place onto the place the Rust page left for it.</summary>
    private void PlaceRustFields()
    {
        if (_rust is null || _rustHost is null) return;
        // The XAML copy moved (laid out again, scrolled with the keyboard): the Rust column follows it.
        var before = _rustTop;
        if (RustColumnTop() is { } now && (before is null || Math.Abs(now - before.Value) > 0.5)) SendRust();
        foreach (var (host, place) in _rustFieldPlaces)
        {
            if (host.ActualWidth <= 0 || !_rustFieldShifts.TryGetValue(host, out var shift)) continue;
            var at = host.TransformToVisual(_rustHost).TransformPoint(new Windows.Foundation.Point(0, 0));
            double x = place.X - (at.X - shift.X), y = place.Y - (at.Y - shift.Y);
            if (Math.Abs(x - shift.X) > 0.5) shift.X = x;
            if (Math.Abs(y - shift.Y) > 0.5) shift.Y = y;
        }
        // The fields are drawn where their twins now are.
        _rustFields?.Sync();
    }
}
