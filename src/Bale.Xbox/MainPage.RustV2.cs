using System.Text;
using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The sign-in pages as native/bale-ui draws them (ui-pages.md B.2 item 9): the server page (the title and lead, the
/// address, its error and HTTP hint, Connect and Advanced, Advanced's scheme pills and port, the nearby servers, the
/// phone card) and the code and password pages (the notices, the title and lines, Username and Password with the
/// show-password button, the errors and hints, the buttons, the code card). Rust draws and edits the text fields
/// (RustTextFields); the XAML text boxes stay as their invisible twins, kept on their places, and keep the text. Rust
/// moves focus (rows top to bottom, Left and Right inside one) and places the column, above the on-screen keyboard.
/// </summary>
public sealed partial class MainPage
{
    private enum SignInScreen { Server, Code, Password }

    /// <summary>What a Rust control stands for.</summary>
    private enum SignInTarget
    {
        Server, Connect, Advanced, Auto, Https, Http, Port, Nearby0, Nearby1,
        Username, Password, Reveal, NewCode, PasswordButton, SignIn, ChangeServer,
    }

    private const string ServerTitle = "Connect to your server";
    private const string ServerLead = "Type the address you use for Silo. Bale tries a secure connection first.";
    private const string CleartextHint = "This address uses unencrypted HTTP. Fine on a trusted home network; avoid it on public Wi-Fi.";
    private const string PhoneTitle = "Easier with a phone";
    private const string PhoneText = "Open Silo on a phone or tablet on the same Wi‑Fi and tap Set up. It finishes this for you.";
    private const string PhoneHint = "Have Silo on your phone? Open it on the same Wi‑Fi to sign in this Xbox.";
    private const string QrFallback = "Use the address\nand code below";

    private SignInScreen _screen;
    private bool _advanced;
    private bool _cleartext;
    private string? _serverError;
    /// <summary>The saved server list couldn't be read: Connect stays off.</summary>
    private bool _connectBlocked;
    private string? _passwordError;
    private bool _providerHintHidden;
    /// <summary>The server turned passwords off on a password-only page: Sign in stays off.</summary>
    private bool _signInBlocked;
    private bool _newCodeShown;
    private string _newCodeText = "Show a new code";
    private SignInTarget _lastFocus = SignInTarget.Server;
    // What each Rust item's controls stand for, by item.
    private readonly List<SignInTarget[]> _itemTargets = [];

    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private RustTextFields? _rustFields;
    private bool _rustEventsAttached;
    private bool _rustWaitingForSize;
    // The text boxes Rust has placed on their fields (Field events); a box not on the page, or not placed yet, stays
    // collapsed, so RustTextFields neither draws its field at the canvas corner nor sends typing to it.
    private readonly HashSet<Control> _placedTwins = [];

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool PasswordOpen => _screen == SignInScreen.Password;

    private void InitRust()
    {
        _failure = new RustPageFailure(PageRoot, Host, RestoreFocus);
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) =>
        {
            _rust?.SetFocused(true);
            ActivateRustFocus();
        };
        Host.LostFocus += (_, _) =>
        {
            _rust?.SetFocused(false);
            // Focus left the Rust page (the top bar, a dialog): no field types, and the keyboard closes.
            if (Host.FocusState == FocusState.Unfocused) _rustFields?.Focus(null);
        };
        foreach (var twin in new Control[] { ServerBox, PortBox, UsernameBox, PasswordInput })
        {
            // As Search's field (SearchField): laid out, invisible, and keeps the text.
            twin.Opacity = 0;
            twin.Visibility = Visibility.Collapsed;
        }
        _rustFields = MakeRustFields(Host);
        _keyboard.Typing = () => _rustFields?.Active?.Twin;
        // The fields are drawn where their twins are: the twins' moves go to Rust.
        FieldLayer.LayoutUpdated += (_, _) => _rustFields?.Sync();
        // Connect and Sign in are drawn dimmed until they can act.
        UsernameBox.TextChanged += (_, _) => UpdateReady();
        PasswordInput.PasswordChanged += (_, _) => UpdateReady();
    }

    /// <summary>Sends the page again: what can act now (Connect, Sign in, Show a new code) is part of it.</summary>
    private void UpdateReady() => SyncRust();

    /// <summary>The Back button shows only where Back stays inside the app.</summary>
    private void UpdateBack()
    {
        var inside = PasswordOpen && !_passwordOnly
            || (_fromAccounts || _screen == SignInScreen.Server) && Frame?.CanGoBack == true;
#if DEBUG_SERVER
        inside |= IsAuthPreview;
#endif
        TopBar.ShowBack = inside;
        SyncRust();
    }

    /// <summary>Opens the Rust page once the page has a size, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown) return;
        if (_rust is not null)
        {
            SendRust();
            return;
        }
        if (PageRoot.ActualWidth < 1 || PageRoot.ActualHeight < 1)
        {
            // Called from OnNavigatedTo before layout: open on the first real size; only a real open failure shows
            // the failure state.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                PageRoot.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        var container = _rustContainer;
        _rust = RustPageFailure.Open(() => RustUi.OpenSignIn(compositor, container, (float)PageRoot.ActualWidth,
            (float)PageRoot.ActualHeight, PixelScale, OnRustEvent));
        if (_rust is null)
        {
            CloseRust();
            _failure.Show();
            return;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
        _rustFields?.Attach(_rust);
        _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
        if (_keyboard.IsVisible) _keyboard.Hide();
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        _rustEventsAttached = true;
        SendRust();
        if (RustPlace(_lastFocus) is { } place) _rust.FocusSignIn(place.Item, place.Index);
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        PageRoot.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        SyncRust();
        // Focus asked for before the page opened (a field, the code page's button) goes there now.
        if (IsShown(_lastFocus)) FocusTarget(_lastFocus);
        else RestoreFocus();
    }

    private void CloseRust()
    {
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        _rustFields?.Detach();
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _itemTargets.Clear();
        _placedTwins.Clear();
        ShowTwins();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private Control? TwinOf(SignInTarget target) => target switch
    {
        SignInTarget.Server => ServerBox,
        SignInTarget.Port => PortBox,
        SignInTarget.Username => UsernameBox,
        SignInTarget.Password => PasswordInput,
        _ => null,
    };

    private SignInTarget? TargetOf(Control twin) =>
        ReferenceEquals(twin, ServerBox) ? SignInTarget.Server
        : ReferenceEquals(twin, PortBox) ? SignInTarget.Port
        : ReferenceEquals(twin, UsernameBox) ? SignInTarget.Username
        : ReferenceEquals(twin, PasswordInput) ? SignInTarget.Password
        : null;

    private string Label(SignInTarget target) => target switch
    {
        // Apple 2d7a4011: while a connect runs, Back stops it (CancelConnect).
        SignInTarget.Connect => _connecting ? "Connecting…" : "Connect",
        SignInTarget.Advanced => "Advanced",
        SignInTarget.Auto => "Auto",
        SignInTarget.Https => "HTTPS",
        SignInTarget.Http => "HTTP",
        SignInTarget.NewCode => _newCodeText,
        SignInTarget.PasswordButton => "Sign in with a password",
        SignInTarget.SignIn => _passwordBusy ? "Signing in…" : "Sign in",
        SignInTarget.ChangeServer => "Change server",
        SignInTarget.Reveal => PasswordInput.PasswordRevealMode == PasswordRevealMode.Visible ? "Hide password" : "Show password",
        _ => string.Empty,
    };

    /// <summary>Whether a button can act now: the others are drawn at 40%.</summary>
    private bool Ready(SignInTarget target) => target switch
    {
        SignInTarget.Connect => !_connecting && !_connectBlocked && !string.IsNullOrWhiteSpace(ServerBox.Text),
        SignInTarget.SignIn => _options.PasswordAvailable && !_signInBlocked
            && AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy),
        SignInTarget.NewCode => !_passwordBusy,
        _ => true,
    };

    /// <summary>The code and password pages' row of buttons, as they show now.</summary>
    private SignInTarget[] SignInActions
    {
        get
        {
            var actions = new List<SignInTarget>(4);
            if (_newCodeShown) actions.Add(SignInTarget.NewCode);
            if (PasswordButtonShown) actions.Add(SignInTarget.PasswordButton);
            if (PasswordOpen) actions.Add(SignInTarget.SignIn);
            actions.Add(SignInTarget.ChangeServer);
            return actions.ToArray();
        }
    }

    /// <summary>The page as it is now: its copy, the fields, the buttons and rows, the card.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        _itemTargets.Clear();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("items");
            void Item(string kind, string gap, SignInTarget[] targets, Action<Utf8JsonWriter>? more = null)
            {
                json.WriteStartObject();
                json.WriteString("kind", kind);
                json.WriteString("gap", gap);
                more?.Invoke(json);
                json.WriteEndObject();
                _itemTargets.Add(targets);
            }
            void Text(string? text, string ink, string gap)
            {
                if (!string.IsNullOrEmpty(text))
                    Item("text", gap, [], j => { j.WriteString("text", text); j.WriteString("ink", ink); });
            }
            void Buttons(string gap, SignInTarget[] buttons, SignInTarget? entry = null)
            {
                Item("buttons", gap, buttons, j =>
                {
                    // FR-4: a move into the row lands on its main control.
                    if (entry is { } main && Array.IndexOf(buttons, main) is var at and >= 0) j.WriteNumber("entry", at);
                    j.WriteStartArray("buttons");
                    foreach (var button in buttons)
                    {
                        j.WriteStartObject();
                        j.WriteString("label", Label(button));
                        j.WriteBoolean("ready", Ready(button));
                        j.WriteEndObject();
                    }
                    j.WriteEndArray();
                });
            }
            void Field(string gap, SignInTarget[] targets, string name, string? width = null, Action<Utf8JsonWriter>? more = null) =>
                Item("field", gap, targets, j =>
                {
                    j.WriteString("name", name);
                    if (width is not null) j.WriteString("width", width);
                    more?.Invoke(j);
                });

            if (_screen == SignInScreen.Server)
            {
                Host.Title = ServerTitle;
                Item("title", "", [], j => j.WriteString("text", ServerTitle));
                Text(ServerLead, "secondary", "s");
                Field("l", [SignInTarget.Server], ServerBox.PlaceholderText);
                Text(_serverError, "destructive", "s");
                Text(_cleartext ? CleartextHint : null, "quaternary", "s");
                Buttons("l", [SignInTarget.Connect, SignInTarget.Advanced]);
                if (_advanced)
                {
                    SignInTarget[] schemes = [SignInTarget.Auto, SignInTarget.Https, SignInTarget.Http];
                    var on = Array.IndexOf(schemes, _scheme switch
                    {
                        ServerSetupScheme.Https => SignInTarget.Https,
                        ServerSetupScheme.Http => SignInTarget.Http,
                        _ => SignInTarget.Auto,
                    });
                    Item("pills", "m", schemes, j =>
                    {
                        // MainPage.Entry: a move into the scheme row lands on the scheme that is on.
                        j.WriteNumber("entry", on);
                        j.WriteStartArray("pills");
                        for (var i = 0; i < schemes.Length; i++)
                        {
                            j.WriteStartObject();
                            j.WriteString("label", Label(schemes[i]));
                            j.WriteBoolean("checked", i == on);
                            j.WriteEndObject();
                        }
                        j.WriteEndArray();
                    });
                    Field("s", [SignInTarget.Port], PortBox.PlaceholderText, "port");
                }
                if (_nearby.Count > 0)
                {
                    Item("header", "l", [], j => j.WriteString("text", "FOUND NEARBY"));
                    for (var i = 0; i < _nearby.Count; i++)
                    {
                        var (name, value) = (_nearby[i].Name, _nearby[i].Server.Authority);
                        Item("row", "s", [i == 0 ? SignInTarget.Nearby0 : SignInTarget.Nearby1],
                            j => { j.WriteString("name", name); j.WriteString("value", value); });
                    }
                }
            }
            else
            {
                Host.Title = SignInTitle;
                var gap = "";
                if (SessionNotice is { } notice)
                {
                    Item("notice", gap, [], j => j.WriteString("text", notice));
                    gap = "s";
                }
                if (_signInServer is { IsSecure: false } server)
                {
                    Item("notice", gap, [], j => { j.WriteString("text", server.Address); j.WriteString("alert", "Not encrypted"); });
                    gap = "s";
                }
                Item("title", gap, [], j => j.WriteString("text", SignInTitle));
                Text(SignInInstructions, "secondary", "s");
                if (!PasswordOpen) Text(PhoneHint, "quaternary", "s");
                if (PasswordOpen)
                {
                    Field("l", [SignInTarget.Username], UsernameBox.PlaceholderText);
                    var revealed = PasswordInput.PasswordRevealMode == PasswordRevealMode.Visible;
                    Field("s", [SignInTarget.Password, SignInTarget.Reveal], PasswordInput.PlaceholderText, "password", j =>
                    {
                        // MainPage.Entry: a move into the row lands on the password, never the button beside it.
                        j.WriteNumber("entry", 0);
                        j.WriteStartObject("button");
                        j.WriteString("icon", revealed ? "eye-off" : "eye");
                        j.WriteString("name", Label(SignInTarget.Reveal));
                        j.WriteEndObject();
                    });
                    Text(_passwordError, "destructive", "s");
                    Text(ProviderHint, "quaternary", "s");
                }
                Buttons("l", SignInActions, PasswordOpen ? SignInTarget.SignIn : null);
            }
            json.WriteEndArray();
            if (_screen == SignInScreen.Server)
            {
                json.WriteStartObject("card");
                json.WriteString("title", PhoneTitle);
                json.WriteString("text", PhoneText);
                json.WriteEndObject();
            }
            else if (CodeCardShown)
            {
                json.WriteStartObject("code");
                if (_codeIcon is { } icon) json.WriteString("icon", icon);
                else
                {
                    if (_qrSvg is { } svg) json.WriteString("qr", svg);
                    if (_qrWaiting) json.WriteBoolean("waiting", true);
                    if (_qrFallback) json.WriteString("fallback", QrFallback);
                    json.WriteString("code", _codeText);
                    json.WriteString("activate", _activateText);
                }
                json.WriteString("status", _pairingStatus);
                if (_pairingBusy) json.WriteBoolean("busy", true);
                json.WriteNumber("mark", ProfileAccent.Mark);
                json.WriteString("qr_name", "Scan to sign in on your phone");
                json.WriteEndObject();
            }
            json.WriteEndObject();
        }
        rust.SetSignIn(Encoding.UTF8.GetString(stream.ToArray()));
        ShowTwins();
        // Enabled, Select opening the keyboard and the reveal follow the page.
        _rustFields?.Sync();
    }

    /// <summary>Only the text boxes of the fields on the page, once placed, are visible to layout and focus.</summary>
    private void ShowTwins()
    {
        foreach (var target in new[] { SignInTarget.Server, SignInTarget.Port, SignInTarget.Username, SignInTarget.Password })
        {
            var twin = TwinOf(target)!;
            var shown = _rust is not null && RustPlace(target) is not null;
            if (!shown) _placedTwins.Remove(twin);
            var visibility = shown && _placedTwins.Contains(twin) ? Visibility.Visible : Visibility.Collapsed;
            if (twin.Visibility != visibility) twin.Visibility = visibility;
        }
    }

    private (int Item, int Index)? RustPlace(SignInTarget target)
    {
        for (var k = 0; k < _itemTargets.Count; k++)
            if (Array.IndexOf(_itemTargets[k], target) is var j and >= 0) return (k, j);
        return null;
    }

    private SignInTarget? RustTarget(int item, int index) =>
        _itemTargets.ElementAtOrDefault(item) is { } targets && index >= 0 && index < targets.Length ? targets[index] : null;

    /// <summary>Whether a control is on the page that shows now.</summary>
    private bool IsShown(SignInTarget target)
    {
        if (_rust is not null) return RustPlace(target) is not null;
        return _screen switch
        {
            SignInScreen.Server => target is SignInTarget.Server or SignInTarget.Connect or SignInTarget.Advanced
                || _advanced && target is SignInTarget.Auto or SignInTarget.Https or SignInTarget.Http or SignInTarget.Port
                || target == SignInTarget.Nearby0 && _nearby.Count > 0 || target == SignInTarget.Nearby1 && _nearby.Count > 1,
            SignInScreen.Password => target is SignInTarget.Username or SignInTarget.Password or SignInTarget.Reveal
                || Array.IndexOf(SignInActions, target) >= 0,
            _ => Array.IndexOf(SignInActions, target) >= 0,
        };
    }

    /// <summary>Focus on a control of the Rust page: a field through its text box, a button by Rust's focus.</summary>
    private void FocusTarget(SignInTarget target)
    {
        _lastFocus = target;
        SyncRust();
        // Not open yet: the first size opens it and focuses this then.
        if (_rust is not { } rust) return;
        if (TwinOf(target) is { } twin)
        {
            FocusRetry.Until(PageRoot, () => !_active || HttpPrompt.IsOpen || _lastFocus != target || _rust is null
                || FocusTwin(twin));
            return;
        }
        _rustFields?.Focus(null);
        if (RustPlace(target) is { } place) rust.FocusSignIn(place.Item, place.Index);
        FocusRetry.Until(PageRoot, () => !_active || HttpPrompt.IsOpen || LeavePromptHost.IsOpen || _lastFocus != target
            || _rust is null || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
    }

    /// <summary>
    /// The sign-in fields as Rust draws them (ui-pages.md B.2 item 9; SkylineAuthFieldStyle): the address (no icon, URL
    /// keyboard), the port (number keyboard), Username (`user`), Password (`lock`). Left and Right move the caret only
    /// while the keyboard is up; otherwise they move on the page.
    /// </summary>
    private RustTextFields MakeRustFields(RustGridHost host)
    {
        var fields = new RustTextFields(host);
        bool Opens() => !_connecting && !_passwordBusy;
        fields.Add(new RustTextFields.Field { Id = "server", Twin = ServerBox, Scope = "url", Caret = "keyboard", Opens = Opens });
        fields.Add(new RustTextFields.Field { Id = "port", Twin = PortBox, Scope = "number", Caret = "keyboard", Opens = Opens });
        fields.Add(new RustTextFields.Field { Id = "username", Twin = UsernameBox, Icon = "user", Scope = "name", Caret = "keyboard", Opens = Opens });
        fields.Add(new RustTextFields.Field { Id = "password", Twin = PasswordInput, Icon = "lock", Scope = "password", Caret = "keyboard", Opens = Opens });
        fields.Activating += field =>
        {
            // Focus asked for on a text box (RestoreFocus, an error, Enter from Username): the same field on the Rust page.
            if (TargetOf(field.Twin) is { } target)
            {
                _lastFocus = target;
                if (_rust is { } rust && RustPlace(target) is { } place) rust.FocusSignIn(place.Item, place.Index);
            }
            fields.Focus(field);
        };
        // Enter with the keyboard up: Username goes on to Password, Password signs in when it can, the address and the
        // port connect.
        fields.Submitted += field =>
        {
            if (ReferenceEquals(field.Twin, UsernameBox))
            {
                _keyboard.Hide();
                FocusTarget(SignInTarget.Password);
            }
            else if (ReferenceEquals(field.Twin, PasswordInput))
            {
                if (AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy)) OnSignInClick();
            }
            else OnConnectClick();
        };
        return fields;
    }

    /// <summary>A text box's focus: its Rust field while the Rust page is open.</summary>
    private bool FocusTwin(Control twin) => _rustFields?.TryFocus(twin) ?? false;

    /// <summary>
    /// The host has focus and Rust's focus is on a field (the page opened there, or focus came back to the host):
    /// typing goes to that field. Rust's Focus event only says when its focus moves, so the first field needs this.
    /// </summary>
    private void ActivateRustFocus()
    {
        if (_rust is null || _rustFields is not { Active: null } fields || Host.FocusState == FocusState.Unfocused
            || TwinOf(_lastFocus) is not { } twin) return;
        fields.Focus(fields.Find(twin));
    }

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            // LeaveBack: the page's own Back (OnBack) takes the key.
        }
    }

    private void OnRustEvent(RustUi.SignInEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null) return;
        var target = RustTarget(first, second);
        switch (kind)
        {
            case RustUi.SignInEventKind.Field:
                if (RustTarget(first, 0) is not { } fieldTarget || TwinOf(fieldTarget) is not { } twin) return;
                using (var place = JsonDocument.Parse(text))
                {
                    var r = place.RootElement.EnumerateArray().Select(v => v.GetDouble()).ToArray();
                    // The twin sits on the field's place, so the keyboard and RustTextFields find it there.
                    Canvas.SetLeft(twin, r[0]);
                    Canvas.SetTop(twin, r[1]);
                    twin.Width = r[2];
                    twin.Height = r[3];
                }
                _placedTwins.Add(twin);
                ShowTwins();
                _rustFields?.Sync();
                break;
            case RustUi.SignInEventKind.Focus:
                if (target is not { } focused) return;
                _lastFocus = focused;
                var free = !HttpPrompt.IsOpen && !LeavePromptHost.IsOpen;
                if (TwinOf(focused) is { } field)
                {
                    // Rust's focus reached a field: typing goes there; the host keeps focus.
                    if (Host.FocusState == FocusState.Unfocused && free) Host.Focus(FocusState.Programmatic);
                    _rustFields?.Focus(_rustFields.Find(field));
                }
                else
                {
                    _rustFields?.Focus(null);
                    if (Host.FocusState == FocusState.Unfocused && free) Host.Focus(FocusState.Programmatic);
                    Host.FocusChanged(-1, text);
                }
                break;
            case RustUi.SignInEventKind.Chosen:
                if (HttpPrompt.IsOpen || LeavePromptHost.IsOpen || target is not { } chosen) return;
                _lastFocus = chosen;
                if (TwinOf(chosen) is { } box)
                {
                    // Select reaches the page only when the field can't open the keyboard (connecting, busy).
                    FocusTwin(box);
                    if (!_connecting && !_passwordBusy) _rustFields?.ShowKeyboard();
                    break;
                }
                switch (chosen)
                {
                    case SignInTarget.Connect: OnConnectClick(); break;
                    case SignInTarget.Advanced: OnAdvancedClick(); break;
                    case SignInTarget.Auto: OnSchemeClick(ServerSetupScheme.Auto); break;
                    case SignInTarget.Https: OnSchemeClick(ServerSetupScheme.Https); break;
                    case SignInTarget.Http: OnSchemeClick(ServerSetupScheme.Http); break;
                    case SignInTarget.Nearby0: OnNearbyClick(0); break;
                    case SignInTarget.Nearby1: OnNearbyClick(1); break;
                    case SignInTarget.Reveal: OnRevealClick(); break;
                    case SignInTarget.NewCode: OnNewCodeClick(); break;
                    case SignInTarget.PasswordButton: OnPasswordClick(); break;
                    case SignInTarget.SignIn: OnSignInClick(); break;
                    case SignInTarget.ChangeServer: OnChangeServerClick(); break;
                }
                SyncRust();
                break;
        }
    }
}
