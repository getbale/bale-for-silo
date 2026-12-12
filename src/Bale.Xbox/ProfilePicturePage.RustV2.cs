#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Under the debug switch `rust-profile-editor` (DebugRustProfileEditor), native/bale-ui also draws Choose a picture
/// (the title, the style pills and Shuffle, the pictures with the current one's check, the big picture and the name)
/// in a host over the page. The XAML page stays built, invisible, and keeps every action: a choice in Rust presses its
/// XAML button. Select on a picture or on Initials changes the editor's draft only (ProfileForm), as on the XAML page;
/// nothing is saved until the editor's Save.
/// </summary>
public sealed partial class ProfilePicturePage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private CancellationTokenSource? _rustLife;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private bool _rustWaitingForSize;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>Opens or closes the Rust page as the switch and the page are now, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustProfileEditor.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        if (_rust is null && (Root.ActualWidth < 1 || Root.ActualHeight < 1))
        {
            // Called from OnNavigatedTo before layout: open on the first real size, then take focus into Rust.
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
                    Title = "Choose a picture",
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // XAML focus that lands on the invisible page (Down from the top bar) moves to the Rust page.
                Body.GotFocus += (_, _) =>
                {
                    if (_rust is not null) FocusRust();
                };
                Root.Children.Insert(Root.Children.IndexOf(Body) + 1, _rustHost);
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenPictures(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            _rustLife = new CancellationTokenSource();
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            Body.Opacity = 0;
            Body.IsHitTestVisible = false;
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (_active && DebugRustProfileEditor.Enabled) FocusRust();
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
        Body.Opacity = 1;
        Body.IsHitTestVisible = true;
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page as the XAML page has it now: the pills, Shuffle and the pictures when shown, the name.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var shown = Pictures.Visibility == Visibility.Visible;
        var current = CurrentSlot();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", Title.Text);
            json.WriteStartArray("pills");
            foreach (var (button, _, style) in _pills)
            {
                json.WriteStartObject();
                json.WriteString("label", AutomationProperties.GetName(button));
                json.WriteBoolean("active", style == _style);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (shown) json.WriteString("shuffle", AutomationProperties.GetName(ShuffleButton));
            else json.WriteNull("shuffle");
            json.WriteStartArray("pictures");
            if (shown)
                for (var index = 0; index < _slots.Count && index < _presets.Count; index++)
                {
                    var url = _presets[index].ImageUrl;
                    _rustPictures[url.AbsoluteUri] = url;
                    json.WriteStartObject();
                    json.WriteString("key", url.AbsoluteUri);
                    json.WriteBoolean("current", index == current);
                    json.WriteString("name", AutomationProperties.GetName(_slots[index].Button));
                    json.WriteEndObject();
                }
            json.WriteEndArray();
            if (_household?.PictureUrl(_form) is { } own)
            {
                _rustPictures[own.AbsoluteUri] = own;
                json.WriteString("preview", own.AbsoluteUri);
            }
            else json.WriteNull("preview");
            json.WriteString("name", PreviewName.Text);
            json.WriteBoolean("placeholder", string.IsNullOrWhiteSpace(_form.Name));
            var mark = ProfileAccent.Mark;
            json.WriteNumber("mark", mark);
            json.WriteNumber("mark_ink", AccentMark.InkOn(mark));
            json.WriteStartObject("places");
            json.WriteStartArray("title");
            json.WriteNumberValue(tokens.ContentLeft);
            json.WriteNumberValue(tokens.SearchHeaderTop);
            json.WriteEndArray();
            json.WriteStartArray("pills");
            json.WriteNumberValue(tokens.ContentLeft);
            json.WriteNumberValue(layout.PicturePillsTop);
            json.WriteNumberValue(layout.PictureGridRight - tokens.ContentLeft);
            json.WriteEndArray();
            json.WriteStartArray("lefts");
            for (var column = 0; column < ProfilesLayout.PictureColumns; column++) json.WriteNumberValue(tokens.Poster.LeftPositions[column]);
            json.WriteEndArray();
            json.WriteNumber("top", layout.PictureGridTop);
            json.WriteNumber("pitch", layout.PictureGridPitch);
            json.WriteNumber("size", layout.GridPictureSize);
            json.WriteStartArray("preview");
            json.WriteNumberValue(layout.PreviewLeft);
            json.WriteNumberValue(layout.PreviewWidth);
            json.WriteNumberValue(layout.PreviewSize);
            json.WriteEndArray();
            json.WriteNumber("bottom", tokens.SafeBottom);
            json.WriteNumber("check", layout.PictureCheckSize);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        rust.SetPictures(Encoding.UTF8.GetString(stream.ToArray()));
    }

    /// <summary>RestoreFocus's way while the Rust page is open: focus on the remembered pill or picture, in Rust.</summary>
    private bool FocusRust()
    {
        SyncRust();
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        var slot = _slots.FindIndex(candidate => ReferenceEquals(candidate.Button, _lastFocus));
        var pill = ReferenceEquals(_lastFocus, ShuffleButton) ? _pills.Count : _pills.FindIndex(p => ReferenceEquals(p.Button, _lastFocus));
        if (slot < 0 && pill < 0) pill = _pills.FindIndex(p => p.Style == _style);
        rust.FocusPictures(pill, slot, _lastSlot);
        FocusRetry.Until(Body, () => !_active || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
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
            // LeaveBack: the page's own Back (OnBack) takes the key, as on the XAML page.
        }
    }

    private void OnRustEvent(DebugRustUi.PicturesEventKind kind, int pill, int picture, string text)
    {
        if (!_active || _rust is not { } rust) return;
        Button? button = picture >= 0 && picture < _slots.Count ? _slots[picture].Button
            : pill >= 0 && pill < _pills.Count ? _pills[pill].Button
            : pill == _pills.Count ? ShuffleButton : null;
        switch (kind)
        {
            case DebugRustUi.PicturesEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case DebugRustUi.PicturesEventKind.Focus:
                if (button is null) break;
                _lastFocus = button;
                if (picture >= 0) _lastSlot = picture;
                _rustHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.PicturesEventKind.Chosen:
                if (button is null) break;
                _lastFocus = button;
                // The XAML button's own Click: a picture or Initials sets the editor's draft and goes back; another
                // style or Shuffle shows other pictures, sent again here.
                new ButtonAutomationPeer(button).Invoke();
                if (_rust is not null && _active)
                {
                    SendRust();
                    _rust.FocusPictures(pill, picture, _lastSlot);
                }
                break;
        }
    }

    /// <summary>A picture through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (_rustPictures.GetValueOrDefault(key) is { } uri) path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.PicturesPicture(key, path);
    }
}
#endif
