using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Choose a picture, over the profile editor (ui-pages.md B.2 item 10), drawn by native/bale-ui: the title, the style
/// pills and Shuffle, the pictures with the current one's check, the big picture and the name. The form is the editor's:
/// only Select on a picture (or on Initials) changes it; looking at other styles doesn't, and nothing is saved until
/// the editor's Save. A failed open shows the error state (RustPageFailure, behavior-spec ST-6).
/// </summary>
public sealed partial class ProfilePicturePage : Page, IBackHandler, IRestoresFocus
{
    private const string Initials = "initials";
    private const string ShuffleLabel = "Shuffle";

    private readonly RustPageFailure _failure;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private IReadOnlyList<ProfileAvatarPresets.Preset> _presets = [];
    private ProfileNavigation? _household;
    private ProfileForm _form = new();
    private string _style = ProfileAvatarPresets.DefaultStyleId;
    private int _batch;
    private int _lastSlot;
    // Where focus was: a pill (Shuffle is the pill after the last style) or a picture; -1 for neither.
    private int _focusPill = -1;
    private int _focusSlot = -1;
    private bool _active;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private CancellationTokenSource? _rustLife;
    private bool _rustWaitingForSize;
    private bool _rustEventsAttached;
    internal bool IsProfilePreview => _household?.IsPreview == true;

    public ProfilePicturePage()
    {
        InitializeComponent();
        TopBar.Attach(this, tagline: "a client for Silo");
        AccentGradient.Attach(Root);
        _failure = new RustPageFailure(Root, Host, RestoreFocus);
        Host.Title = "Choose a picture";
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private static IReadOnlyList<ProfileAvatarPresets.Style> Styles => ProfileAvatarPresets.Styles;

    protected override void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        if (args.Parameter is not ProfilePictureNavigation request) return;
        _active = true;
        _household = request.Household;
        _form = request.Form;
        _style = _form.AvatarStyleId;
        _batch = _form.AvatarBatch;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
        if (_style == Initials) _focusPill = ActivePill();
        else _focusSlot = _lastSlot;
        RestoreFocus();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
        CloseRust();
        _failure.Hide();
        // Only the editor carries the household on.
        if (args.SourcePageType != typeof(ProfileEditorPage)) _household?.Repository.Management.End();
        base.OnNavigatedFrom(args);
    }

    private void ShowPresets() => _presets = ProfileAvatarPresets.Batch(_style, _batch);

    /// <summary>The form's picture among those shown, or -1.</summary>
    private int CurrentSlot()
    {
        if (_style == Initials) return -1;
        var reference = _form.EffectiveAvatar;
        for (var index = 0; index < _presets.Count; index++)
            if (_presets[index].Reference == reference) return index;
        return -1;
    }

    private int ActivePill()
    {
        for (var index = 0; index < Styles.Count; index++)
            if (Styles[index].Id == _style) return index;
        return 0;
    }

    private void OnStyleChosen(string style)
    {
        if (!_active) return;
        if (style == Initials)
        {
            _form.SelectStyle(Initials);
            Frame.GoBack();
            return;
        }
        if (style == _style) return;
        _style = style;
        _batch = style == _form.AvatarStyleId ? _form.AvatarBatch : 0;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
    }

    private void OnShuffle()
    {
        if (!_active) return;
        _batch++;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
    }

    private void OnPictureChosen(int index)
    {
        if (!_active || index < 0 || index >= _presets.Count) return;
        _form.SelectAvatar(_presets[index], _batch);
        Frame.GoBack();
    }

    public bool OnBack()
    {
        if (Frame.CanGoBack) Frame.GoBack();
        return true;
    }

    /// <summary>Focus on the remembered pill or picture, in Rust; Retry while the error state shows.</summary>
    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        SyncRust();
        if (_rust is not { } rust) return;
        var pill = _focusPill;
        if (_focusSlot < 0 && pill < 0) pill = ActivePill();
        rust.FocusPictures(pill, _focusSlot, _lastSlot);
        FocusRetry.Until(Root, () => !_active || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
    }

    /// <summary>Opens the Rust page once the page has a size, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown) return;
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
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            var container = _rustContainer;
            _rust = RustPageFailure.Open(() => RustUi.OpenPictures(compositor, container, (float)Root.ActualWidth,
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
        if (_active) RestoreFocus();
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
        _rustPictures.Clear();
        Host.Clear();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page now: the pills, Shuffle and the pictures when shown, the big picture and the name.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var shown = _style != Initials;
        var current = CurrentSlot();
        var named = !string.IsNullOrWhiteSpace(_form.Name);
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("title", Host.Title);
            json.WriteStartArray("pills");
            foreach (var style in Styles)
            {
                json.WriteStartObject();
                json.WriteString("label", style.Label);
                json.WriteBoolean("active", style.Id == _style);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (shown) json.WriteString("shuffle", ShuffleLabel);
            else json.WriteNull("shuffle");
            json.WriteStartArray("pictures");
            if (shown)
                for (var index = 0; index < ProfilesLayout.PictureColumns * ProfilesLayout.PictureRows && index < _presets.Count; index++)
                {
                    var url = _presets[index].ImageUrl;
                    _rustPictures[url.AbsoluteUri] = url;
                    json.WriteStartObject();
                    json.WriteString("key", url.AbsoluteUri);
                    json.WriteBoolean("current", index == current);
                    json.WriteString("name", index == current ? $"Picture {index + 1}, current" : $"Picture {index + 1}");
                    json.WriteEndObject();
                }
            json.WriteEndArray();
            if (_household?.PictureUrl(_form) is { } own)
            {
                _rustPictures[own.AbsoluteUri] = own;
                json.WriteString("preview", own.AbsoluteUri);
            }
            else json.WriteNull("preview");
            json.WriteString("name", named ? _form.Name : "Name");
            json.WriteBoolean("placeholder", !named);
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

    private void OnRustEvent(RustUi.PicturesEventKind kind, int pill, int picture, string text)
    {
        if (!_active || _rust is not { } rust) return;
        var known = picture >= 0 || (pill >= 0 && pill <= Styles.Count);
        switch (kind)
        {
            case RustUi.PicturesEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
            case RustUi.PicturesEventKind.Focus:
                if (!known) break;
                Remember(pill, picture);
                Host.FocusChanged(-1, text);
                break;
            case RustUi.PicturesEventKind.Chosen:
                if (!known) break;
                Remember(pill, picture);
                // A picture or Initials sets the editor's draft and goes back; another style or Shuffle shows other
                // pictures, sent again here.
                if (picture >= 0) OnPictureChosen(picture);
                else if (pill < Styles.Count) OnStyleChosen(Styles[pill].Id);
                else OnShuffle();
                if (_rust is not null && _active)
                {
                    SendRust();
                    _rust.FocusPictures(pill, picture, _lastSlot);
                }
                break;
        }
    }

    private void Remember(int pill, int picture)
    {
        if (picture >= 0)
        {
            _focusSlot = _lastSlot = picture;
            _focusPill = -1;
        }
        else
        {
            _focusPill = pill;
            _focusSlot = -1;
        }
    }

    /// <summary>A picture through the artwork cache; null when it can't be had.</summary>
    private async Task DeliverPictureAsync(RustUi rust, string key, CancellationToken cancellation)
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
