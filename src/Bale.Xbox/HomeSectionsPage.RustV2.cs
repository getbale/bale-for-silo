#if DEBUG_SERVER
using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// Under the debug switch `rust-home-sections` (DebugRustHomeSections), native/bale-ui draws Customize Home (title,
/// pills, row cards, hidden heading, message and hint) in a host over the page and moves the focus in Rest and
/// Grabbed. The XAML page stays laid out, invisible, and keeps the editor, the modes and the saving: Select, Right
/// (row options), Up/Down while grabbed and the pills come back as events and run the XAML handlers; the option
/// panels use the shared menu over the host.
/// </summary>
public sealed partial class HomeSectionsPage
{
    private RustGridHost? _rustHost;
    private OverlayMenuPanel? _rustPanel;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustRedirectsHooked;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustFocused => _rust is not null && _rustHost is { FocusState: not FocusState.Unfocused };

    private Button[] Pills => [_addPill, _optionsPill, _donePill];

    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustHomeSections.Enabled || !_active)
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
                    Title = "Customize Home",
                };
                _rustHost.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
                _rustHost.KeyDown += OnRustKey;
                _rustHost.KeyUp += (_, e) =>
                {
                    if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
                };
                _rustHost.GotFocus += (_, _) => _rust?.SetFocused(true);
                _rustHost.LostFocus += (_, _) => _rust?.SetFocused(false);
                // Over the XAML page, under the panel overlay and the reset prompt.
                Root.Children.Insert(Root.Children.IndexOf(Overlay), _rustHost);
            }
            if (!_rustRedirectsHooked)
            {
                _rustRedirectsHooked = true;
                foreach (var pill in Pills)
                {
                    pill.GettingFocus += KeepOutsideFocus;
                    pill.GotFocus += (_, _) => { if (_rust is not null) FocusRustPill(pill); };
                }
                _list.GettingFocus += KeepOutsideFocus;
                _list.GotFocus += (_, e) =>
                {
                    if (_rust is null) return;
                    var card = _cards.Values.FirstOrDefault(card => ReferenceEquals(card.Button, e.OriginalSource));
                    if (card is not null) FocusRustCard(card);
                    else FocusRustHost();
                };
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = DebugRustUi.OpenSections(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            SetXamlShown(false);
            _rustLife = new CancellationTokenSource();
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private bool ShowRustPanel(FrameworkElement anchor, IReadOnlyList<PanelEntry> entries, Mode mode,
        double? rowTop)
    {
        if (_rust is not { IsOpen: true } || entries.All(entry => entry.Heading)) return false;
        if (_rustPanel is null)
        {
            _rustPanel = new OverlayMenuPanel { UseRust = true, HomeLayout = Layout };
            _rustPanel.Dismissed += () => ClosePanel();
            Root.Children.Insert(Root.Children.IndexOf(ResetPrompt), _rustPanel);
        }

        var panel = _rustPanel;
        var rows = entries.Select(entry => new OverlayMenuRow(entry.Label,
            () => { if (Owns) entry.Act?.Invoke(); }, entry.Detail,
            Muted: entry.Act is null && !entry.Heading, Heading: entry.Heading,
            Destructive: entry.Destructive)).ToArray();
        // B.3: every menu is the standard width; the Add row picker hangs below its pill like Options
        // (decision 31) and names itself, so a capped list's count has a title beside it.
        var width = Layout.OptionsWidth;
        var title = mode == Mode.Picker ? "Add row" : null;
        var top = rowTop ?? Layout.ListTop;
        if (mode == Mode.Options && rowTop is null && !ReferenceEquals(anchor, _optionsPill))
            top = anchor.TransformToVisual(Root).TransformPoint(new Point()).Y;
        panel.RustKeyDown = (key, repeat) =>
        {
            if (mode != Mode.Options || SettingsInput.HorizontalStep(key) >= 0) return false;
            if (!repeat) ClosePanel();
            return true;
        };
        panel.Show(title, rows, () => new Rect(Tokens.ContentRight - width, top, width, 0));
        if (!panel.RustShown)
        {
            panel.Hide(_rustHost);
            return false;
        }

        _panelReturn = anchor as Button;
        SetMode(mode);
        return true;
    }

    private void SetXamlShown(bool shown)
    {
        foreach (var element in new UIElement?[] { _titleBlock, _pillsPanel, _viewport, _message, _hint })
        {
            if (element is null) continue;
            element.Opacity = shown ? 1 : 0;
            element.IsHitTestVisible = shown;
        }
    }

    private void KeepOutsideFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (_rust is null || args.OldFocusedElement is not DependencyObject old) return;
        if (!XamlFocusRouter.Within(old, this)) args.TryCancel();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        SyncRust();
        if (_rust is not null && _mode is not (Mode.Options or Mode.Picker) && !ResetPrompt.IsOpen) RestoreFocus();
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
        _rustLife?.Cancel();
        _rustLife = null;
        _rustPictures.Clear();
        SetXamlShown(true);
        if (hadFocus && _active) RestoreFocus();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page as the XAML page has it now: its mode, rows, message and hint, with the layout's places.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            var mode = ResetPrompt.IsOpen ? "panel" : _mode switch
            {
                Mode.Loading => "loading",
                Mode.Grabbed => "grabbed",
                Mode.Busy => "busy",
                Mode.Options or Mode.Picker => "panel",
                _ => "rest",
            };
            json.WriteString("mode", mode);
            json.WriteString("title", "Customize Home");
            json.WriteStartArray("pills");
            foreach (var pill in Pills) json.WriteStringValue(pill.Content as string ?? string.Empty);
            json.WriteEndArray();
            json.WriteStartArray("rows");
            var display = _editor?.DisplayRows ?? [];
            foreach (var row in display)
            {
                if (!_cards.TryGetValue(row.Id, out var card)) continue;
                json.WriteStartObject();
                json.WriteString("name", card.Name);
                json.WriteString("tag", card.Tag);
                json.WriteString("count", card.Count);
                json.WriteBoolean("hidden", row.Hidden);
                json.WriteStartArray("thumbs");
                foreach (var uri in card.ThumbUrls)
                {
                    _rustPictures[uri.AbsoluteUri] = uri;
                    json.WriteStringValue(uri.AbsoluteUri);
                }
                json.WriteEndArray();
                json.WriteString("label", card.Label);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteNumber("visible", _editor?.VisibleRows.Count ?? 0);
            json.WriteString("heading", _hiddenHeading.Text);
            if (_message.Visibility == Visibility.Visible) json.WriteString("message", _message.Text);
            else json.WriteNull("message");
            json.WriteString("hint", _hint.Text);
            json.WriteBoolean("hint_error", _error is not null && _mode == Mode.Rest);
            json.WriteStartObject("places");
            json.WriteNumber("title_top", Layout.TitleTop);
            json.WriteNumber("pills_top", Layout.PillsTop);
            json.WriteNumber("pill", Tokens.TabHeight);
            json.WriteNumber("list_top", Layout.ListTop);
            json.WriteNumber("hint_top", Layout.HintTop);
            Numbers(json, "card", Layout.CardPadding, Layout.CardHeight, Layout.CardRadius);
            json.WriteNumber("card_gap", Layout.CardGap);
            json.WriteNumber("icon", Layout.IconSize);
            Numbers(json, "thumb", Layout.ThumbWidth, Layout.ThumbHeight, Layout.ThumbRadius);
            Numbers(json, "badge", Layout.BadgePadding, Layout.BadgeRadius);
            json.WriteNumber("hidden_inset", Layout.HiddenHeadingInset);
            json.WriteNumber("hidden_opacity", Layout.HiddenOpacity);
            json.WriteEndObject();
            json.WriteEndObject();
        }
        rust.SetSections(Encoding.UTF8.GetString(stream.ToArray()));

        static void Numbers(Utf8JsonWriter json, string name, params double[] values)
        {
            json.WriteStartArray(name);
            foreach (var value in values) json.WriteNumberValue(value);
            json.WriteEndArray();
        }
    }

    private bool FocusRustHost() =>
        _rustHost is { } host && host.Focus(FocusState.Keyboard) && host.FocusState != FocusState.Unfocused;

    /// <summary>Focus on <paramref name="card"/>'s row on the Rust page; false when the Rust page is off.</summary>
    private bool FocusRustCard(RowCard card)
    {
        if (_rust is not { } rust || _editor is null) return false;
        var index = _editor.DisplayRows.ToList().FindIndex(row => row.Id == card.Id);
        if (index < 0) return false;
        SendRust();
        rust.FocusSections(row: true, index);
        FocusRetry.Until(this, () => !Owns || _rust is null || FocusRustHost());
        ShowHint();
        return true;
    }

    private bool FocusRustPill(Button pill)
    {
        if (_rust is not { } rust) return false;
        var index = Array.IndexOf(Pills, pill);
        if (index < 0) return false;
        _lastPill = pill;
        SendRust();
        rust.FocusSections(row: false, index);
        FocusRetry.Until(this, () => !Owns || _rust is null || FocusRustHost());
        return true;
    }

    private async Task DeliverRustPictureAsync(DebugRustUi rust, string key, CancellationToken cancellation)
    {
        string? path = null;
        try
        {
            if (_rustPictures.GetValueOrDefault(key) is { } uri) path = await Artwork.CachedFileAsync(uri);
        }
        catch (Exception ex)
        {
            Log.Error("Rust home sections picture", ex);
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.SectionsPicture(key, path);
    }

    private RowCard? RustRow(int index) =>
        _editor is { } editor && index >= 0 && index < editor.DisplayRows.Count
            && _cards.TryGetValue(editor.DisplayRows[index].Id, out var card) ? card : null;

    private void OnRustKey(object sender, KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(_lastPill ?? _donePill);
                e.Handled = true;
                break;
            // LeaveBack: the page's own preview handler already took Back.
        }
    }

    private void OnRustEvent(DebugRustUi.SectionsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case DebugRustUi.SectionsEventKind.Focus:
                _rustHost?.FocusChanged(first == 1 ? second : -1, text);
                if (first == 0 && second >= 0 && second < Pills.Length) _lastPill = Pills[second];
                else if (first == 1 && RustRow(second) is { } focused && focused.Id != _focusedId)
                {
                    _focusedId = focused.Id;
                    ShowHint();
                }
                break;
            case DebugRustUi.SectionsEventKind.Pill when first >= 0 && first < Pills.Length:
                if (ReferenceEquals(Pills[first], _donePill)) OnBack();
                else if (FrameworkElementAutomationPeer.CreatePeerForElement(Pills[first]) is ButtonAutomationPeer peer) peer.Invoke();
                break;
            case DebugRustUi.SectionsEventKind.Select when RustRow(first) is { } card:
                _focusedId = card.Id;
                OnCardSelected(card);
                break;
            case DebugRustUi.SectionsEventKind.Options when RustRow(first) is { } card:
                _focusedId = card.Id;
                if (double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var top))
                    OpenRowOptions(card, top);
                break;
            case DebugRustUi.SectionsEventKind.Step:
                MoveGrabbed(first);
                break;
            case DebugRustUi.SectionsEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
#endif
