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
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// native/bale-ui draws Customize Home (title, pills, row cards, hidden heading, message and hint) in Host and moves the
/// focus in Rest and Grabbed. Select, Right (row options), Up/Down while grabbed and the pills come back as events; the
/// option panels use the shared menu over Host. A failed open shows the error state (RustPageFailure, behavior-spec
/// ST-6).
/// </summary>
public sealed partial class HomeSectionsPage
{
    private RustPageFailure _failure = null!;
    private OverlayMenuPanel? _rustPanel;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private bool _rustWaitingForSize;
    private bool _rustEventsAttached;
    private readonly Dictionary<string, Uri> _rustPictures = [];
    private CancellationTokenSource? _rustLife;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustFocused => _rust is not null && Host.FocusState != FocusState.Unfocused;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, () =>
        {
            SyncRust();
            RestoreFocus();
        });
        Host.Title = "Customize Home";
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
    }

    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active)
        {
            CloseRust();
            _failure.Hide();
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
            _rust = RustPageFailure.Open(() => RustUi.OpenSections(compositor, container, (float)Root.ActualWidth,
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
        }
        SendRust();
    }

    /// <summary>
    /// Shows a panel (row options, page options or Add row) in the shared menu: below its pill, or from the row's top
    /// (<paramref name="rowTop"/>, from the Rust page). <paramref name="returnTo"/>: the pill that gets focus back, or
    /// null for the row.
    /// </summary>
    private void ShowPanel(Pill? returnTo, IReadOnlyList<PanelEntry> entries, Mode mode, double? rowTop)
    {
        if (_rust is not { IsOpen: true } || entries.All(entry => entry.Heading)) return;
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
        panel.RustKeyDown = (key, repeat) =>
        {
            if (mode != Mode.Options || SettingsInput.HorizontalStep(key) >= 0) return false;
            if (!repeat) ClosePanel();
            return true;
        };
        panel.Show(title, rows, () => new Rect(Tokens.ContentRight - width, top, width, 0));
        if (!panel.RustShown)
        {
            // The shared menu couldn't draw (it logs why): the page stays at rest with focus where it was.
            panel.Hide(Host);
            return;
        }

        _panelReturn = returnTo;
        SetMode(mode);
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (!_active) return;
        SyncRust();
        if (_mode is not (Mode.Options or Mode.Picker) && !ResetPrompt.IsOpen) RestoreFocus();
    }

    private void CloseRust()
    {
        if (_rustWaitingForSize)
        {
            Root.SizeChanged -= OnRustFirstSize;
            _rustWaitingForSize = false;
        }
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
        _rustLife = null;
        _rustPictures.Clear();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The page now: its mode, rows, message and hint, with the layout's places.</summary>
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
            foreach (var pill in PillLabels) json.WriteStringValue(pill);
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
            json.WriteString("heading", _hiddenHeading);
            if (_message is { } message) json.WriteString("message", message);
            else json.WriteNull("message");
            json.WriteString("hint", _hint);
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

    private bool FocusRustHost() => Host.Focus(FocusState.Keyboard) && Host.FocusState != FocusState.Unfocused;

    /// <summary>Focus on <paramref name="card"/>'s row on the Rust page (remembered when the page isn't open).</summary>
    private void FocusRustCard(RowCard card)
    {
        if (_rust is not { } rust || _editor is null) return;
        var index = _editor.DisplayRows.ToList().FindIndex(row => row.Id == card.Id);
        if (index < 0) return;
        SendRust();
        rust.FocusSections(row: true, index);
        FocusRetry.Until(this, () => !Owns || _rust is null || FocusRustHost());
        ShowHint();
    }

    private void FocusRustPill(Pill pill)
    {
        if (_rust is not { } rust) return;
        SendRust();
        rust.FocusSections(row: false, (int)pill);
        FocusRetry.Until(this, () => !Owns || _rust is null || FocusRustHost());
    }

    private async Task DeliverRustPictureAsync(RustUi rust, string key, CancellationToken cancellation)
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
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            // LeaveBack: the page's own preview handler already took Back.
        }
    }

    private void OnRustEvent(RustUi.SectionsEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is not { } rust) return;
        switch (kind)
        {
            case RustUi.SectionsEventKind.Focus:
                Host.FocusChanged(first == 1 ? second : -1, text);
                if (first == 0 && second >= 0 && second < PillLabels.Length) _lastPill = (Pill)second;
                else if (first == 1 && RustRow(second) is { } focused && focused.Id != _focusedId)
                {
                    _focusedId = focused.Id;
                    ShowHint();
                }
                break;
            case RustUi.SectionsEventKind.Pill when first >= 0 && first < PillLabels.Length:
                _lastPill = (Pill)first;
                switch ((Pill)first)
                {
                    case Pill.Add: _ = OpenPickerAsync(); break;
                    case Pill.Options: OpenPageOptions(); break;
                    default: OnBack(); break;
                }
                break;
            case RustUi.SectionsEventKind.Select when RustRow(first) is { } card:
                _focusedId = card.Id;
                OnCardSelected(card, double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture,
                    out var selectTop) ? selectTop : null);
                break;
            case RustUi.SectionsEventKind.Options when RustRow(first) is { } card:
                _focusedId = card.Id;
                if (double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var top))
                    OpenRowOptions(card, top);
                break;
            case RustUi.SectionsEventKind.Step:
                MoveGrabbed(first);
                break;
            case RustUi.SectionsEventKind.WantPictures:
                using (var keys = JsonDocument.Parse(text))
                    foreach (var key in keys.RootElement.EnumerateArray().Select(element => element.GetString() ?? string.Empty))
                        _ = DeliverRustPictureAsync(rust, key, _rustLife?.Token ?? CancellationToken.None);
                break;
        }
    }
}
