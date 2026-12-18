using System.Text;
using System.Text.Json;
using Bale.Core.Auth;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Who's watching and Manage profiles (ui-pages.md B.2 item 10), drawn by native/bale-ui in Host: the title, the account
/// line, the pictures with their names, the inline error and the buttons. This page keeps the state, the actions and
/// focus memory; Rust moves focus inside the page. A failed open shows the error state (RustPageFailure, behavior-spec
/// ST-6). The loading screen, the full-screen error (the shared Rust error state), the PIN pad and the dialogs live
/// above Host.
/// </summary>
public sealed partial class ProfilesPage
{
    /// <summary>The picker's buttons, in their order on screen.</summary>
    private enum PickerAction { Manage, ChangeAccount, SignOut, Done }

    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    // The pictures' files by key: the tint pictures from the package, the avatars from their address.
    private readonly Dictionary<string, Uri?> _rustPictures = [];
    private CancellationTokenSource? _rustLife;
    private bool _rustEventsAttached;

    private List<ProfileView> _views = [];
    private PickerAction[] _actions = [PickerAction.ChangeAccount, PickerAction.SignOut];
    private string? _accountName;
    private string _inlineError = string.Empty;
    private bool _inlineErrorShown;
    // The picker shows (not the first load or its full-screen error).
    private bool _pickerShown;
    // SyncRust came before the page had a size: the first SizeChanged opens the page.
    private bool _rustWaitingForSize;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, () =>
        {
            SyncRust();
            RestoreFocus();
        });
        Host.Title = "Who's watching?";
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    /// <summary>Manage first (the household primary's, never account-role gated); managing shows only Done.</summary>
    private static PickerAction[] PickerActions(bool canManage, bool managing) =>
        managing ? [PickerAction.Done]
        : canManage ? [PickerAction.Manage, PickerAction.ChangeAccount, PickerAction.SignOut]
        : [PickerAction.ChangeAccount, PickerAction.SignOut];

    private static (string Label, string Icon) Describe(PickerAction action) => action switch
    {
        PickerAction.Manage => ("Manage profiles", "pencil"),
        PickerAction.ChangeAccount => ("Change account", "arrow-left-right"),
        PickerAction.SignOut => ("Sign out", "log-out"),
        _ => ("Done", "check"),
    };

    private void ShowHeading(bool managing)
    {
        TopBar.ShowBack = managing;
        SyncRust();
    }

    /// <summary>Opens or closes the Rust page as the picker is now, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || !_pickerShown)
        {
            CloseRust();
            _failure.Hide();
            return;
        }
        if (_failure.IsShown) return;
        if (_rust is null && (Root.ActualWidth < 1 || Root.ActualHeight < 1))
        {
            // Called before layout (Switch profile opens the page with no size yet): open on the first real size.
            // Only a real open failure shows the failure state.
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
            _rust = RustPageFailure.Open(() => RustUi.OpenProfiles(compositor, container, (float)Root.ActualWidth,
                (float)Root.ActualHeight, PixelScale, OnRustEvent));
            if (_rust is null)
            {
                CloseRust();
                _failure.Show();
                return;
            }
            _rustLife = new CancellationTokenSource();
            ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
            _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
            _rustEventsAttached = true;
        }
        SendRust();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        SyncRust();
        RestoreFocus();
    }

    private void CloseRust()
    {
        _rustLife?.Cancel();
        _rustLife = null;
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
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page now: its heading, tiles, inline error and buttons.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var managing = _gate?.IsManaging == true;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", managing ? "Manage profiles" : "Who's watching?");
            json.WriteString("subtitle", managing ? "Choose a profile to change it."
                : string.IsNullOrEmpty(_accountName) ? string.Empty : $"Signed in as {_accountName}");
            json.WriteBoolean("subtitle_secondary", managing);
            json.WriteString("error", _inlineErrorShown ? _inlineError : string.Empty);
            json.WriteStartArray("tiles");
            foreach (var view in _views)
            {
                json.WriteStartObject();
                json.WriteString("name", view.Name);
                json.WriteString("initial", view.Initial);
                json.WriteString("spoken", view.AccessibleName);
                if (view.IsAdd) json.WriteBoolean("add", true);
                else
                {
                    var fill = $"fill:{ProfileTilePalette.Tint(view.Profile.Id ?? string.Empty):X8}";
                    _rustPictures[fill] = null;
                    json.WriteString("fill", fill);
                    if (view.AvatarUrl is { } url)
                    {
                        _rustPictures[url.AbsoluteUri] = url;
                        json.WriteString("picture", url.AbsoluteUri);
                    }
                    else json.WriteNull("picture");
                    if (view.IsLocked) json.WriteBoolean("locked", true);
                    if (view.IsManaging) json.WriteBoolean("badge", true);
                }
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("buttons");
            foreach (var action in _actions)
            {
                var (label, icon) = Describe(action);
                json.WriteStartObject();
                json.WriteString("label", label);
                json.WriteString("icon", icon);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        rust.SetProfiles(Encoding.UTF8.GetString(stream.ToArray()));
    }

    /// <summary>Focus on the remembered tile or button, in Rust.</summary>
    private void FocusRust()
    {
        if (_rust is not { } rust) return;
        if (_focusInUtilities || _views.Count == 0)
        {
            var index = _lastAction is { } last ? Array.IndexOf(_actions, last) : -1;
            // The last profile goes along: Up from the buttons returns to it.
            rust.FocusProfiles(_views.Count == 0 ? -1 : Math.Clamp(_lastProfileIndex, 0, _views.Count - 1), Math.Max(0, index));
        }
        else rust.FocusProfiles(Math.Clamp(_lastProfileIndex, 0, _views.Count - 1), -1);
        FocusRetry.Until(this, () => !_active || PinPrompt.IsOpen || SignOutPrompt.IsOpen || RememberPrompt.IsOpen
            || LeavePromptHost.IsOpen || _rust is null || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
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

    private void OnRustEvent(RustUi.ProfilesEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case RustUi.ProfilesEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case RustUi.ProfilesEventKind.Focus:
                if (first >= 0 && first < _views.Count)
                {
                    _lastProfileIndex = first;
                    _focusInUtilities = false;
                }
                else if (second >= 0 && second < _actions.Length)
                {
                    _focusInUtilities = true;
                    _lastAction = _actions[second];
                }
                Host.FocusChanged(-1, text);
                break;
            case RustUi.ProfilesEventKind.Chosen:
                if (PinPrompt.IsOpen || SignOutPrompt.IsOpen || RememberPrompt.IsOpen || LeavePromptHost.IsOpen) return;
                if (first >= 0 && first < _views.Count)
                {
                    _lastProfileIndex = first;
                    OnProfileClick(_views[first]);
                }
                else if (second >= 0 && second < _actions.Length)
                {
                    var action = _actions[second];
                    _lastAction = action;
                    switch (action)
                    {
                        case PickerAction.Manage: OnManageClick(); break;
                        case PickerAction.ChangeAccount: OnChangeAccountClick(); break;
                        case PickerAction.SignOut: OnSignOutClick(); break;
                        default: OnDoneClick(); break;
                    }
                }
                break;
        }
    }

    /// <summary>A tint picture from the package, an avatar through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverPictureAsync(RustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (key.StartsWith("fill:", StringComparison.Ordinal))
                path = Path.Combine(Package.Current.InstalledLocation.Path, "Assets", $"ProfileAvatar-{key[5..]}.png");
            else if (_rustPictures.GetValueOrDefault(key) is { } uri)
                path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust profile picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.ProfilesPicture(key, path);
    }
}
