#if DEBUG_SERVER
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
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-profiles` (DebugRustProfiles): native/bale-ui draws Who's watching and Manage profiles (the
/// title, the account line, the pictures with their names, the inline error and the buttons) in a host over the
/// picker; the XAML picker stays built, invisible, and keeps every action. Loading, the full-screen error, the PIN pad
/// and the dialogs stay XAML, over the Rust page.
/// </summary>
public sealed partial class ProfilesPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    // The pictures' files by key: the tint pictures from the package, the avatars from their address.
    private readonly Dictionary<string, Uri?> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustOpen => _rust is not null;

    /// <summary>Opens or closes the Rust page as the switch and the picker are now, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustProfiles.Enabled || !_active || PickerPanel.Visibility != Visibility.Visible)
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
                    XYFocusKeyboardNavigation = Windows.UI.Xaml.Input.XYFocusKeyboardNavigationMode.Disabled,
                    Title = "Who's watching?",
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // Over the picker, under the loading screen, the error screen, the PIN pad and the dialogs.
                Root.Children.Insert(Root.Children.IndexOf(PickerPanel) + 1, _rustHost);
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenProfiles(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            _rustLife = new CancellationTokenSource();
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            PickerPanel.Opacity = 0;
            PickerPanel.IsHitTestVisible = false;
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void CloseRust()
    {
        if (_rustHost is null) return;
        _rustLife?.Cancel();
        _rustLife = null;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        PickerPanel.Opacity = 1;
        PickerPanel.IsHitTestVisible = true;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private static string Icon(Button button) =>
        button.Name switch
        {
            nameof(ManageButton) => "pencil",
            nameof(ChangeAccountButton) => "arrow-left-right",
            nameof(SignOutButton) => "log-out",
            _ => "check",
        };

    /// <summary>The page as the XAML picker has it now: its heading, tiles, inline error and visible buttons.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var managing = _gate?.IsManaging == true;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", _title.Text);
            json.WriteString("subtitle", _subtitle.Text);
            json.WriteBoolean("subtitle_secondary", managing);
            json.WriteString("error", _inlineError.Visibility == Visibility.Visible ? _inlineError.Text : string.Empty);
            json.WriteStartArray("tiles");
            foreach (var tile in _tiles)
            {
                var view = tile.View;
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
            foreach (var button in Actions())
            {
                json.WriteStartObject();
                // PillButton.Labelled moved the label into its own text block; the button's name keeps it.
                json.WriteString("label", Windows.UI.Xaml.Automation.AutomationProperties.GetName(button));
                json.WriteString("icon", Icon(button));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        rust.SetProfiles(Encoding.UTF8.GetString(stream.ToArray()));
    }

    /// <summary>RestoreFocus's way while the Rust page is open: focus on the remembered tile or button, in Rust.</summary>
    private bool FocusRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        if (_focusInUtilities || _tiles.Count == 0)
        {
            var actions = Actions();
            var index = _lastAction is Button last ? Array.IndexOf(actions, last) : -1;
            // The last profile goes along: Up from the buttons returns to it, as on the XAML picker.
            rust.FocusProfiles(_tiles.Count == 0 ? -1 : Math.Clamp(_lastProfileIndex, 0, _tiles.Count - 1), Math.Max(0, index));
        }
        else rust.FocusProfiles(Math.Clamp(_lastProfileIndex, 0, _tiles.Count - 1), -1);
        FocusRetry.Until(this, () => !_active || PinPrompt.IsOpen || SignOutPrompt.IsOpen || RememberPrompt.IsOpen
            || LeavePromptHost.IsOpen || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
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
            // LeaveBack: the page's own Back (OnBack) takes the key, as on the XAML picker.
        }
    }

    private void OnRustEvent(DebugRustUi.ProfilesEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        var actions = Actions();
        switch (kind)
        {
            case DebugRustUi.ProfilesEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case DebugRustUi.ProfilesEventKind.Focus:
                if (first >= 0 && first < _tiles.Count)
                {
                    _lastProfileIndex = first;
                    _focusInUtilities = false;
                }
                else if (second >= 0 && second < actions.Length)
                {
                    _focusInUtilities = true;
                    _lastAction = actions[second];
                }
                _rustHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.ProfilesEventKind.Chosen:
                if (PinPrompt.IsOpen || SignOutPrompt.IsOpen || RememberPrompt.IsOpen || LeavePromptHost.IsOpen) return;
                if (first >= 0 && first < _tiles.Count)
                {
                    _lastProfileIndex = first;
                    OnProfileClick(_tiles[first].View);
                }
                else if (second >= 0 && second < actions.Length)
                {
                    var button = actions[second];
                    _lastAction = button;
                    if (button == ManageButton) OnManageClick(button, new RoutedEventArgs());
                    else if (button == ChangeAccountButton) OnChangeAccountClick(button, new RoutedEventArgs());
                    else if (button == SignOutButton) OnSignOutClick(button, new RoutedEventArgs());
                    else if (button == DoneButton) OnDoneClick(button, new RoutedEventArgs());
                }
                break;
        }
    }

    /// <summary>A tint picture from the package, an avatar through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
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
#endif
