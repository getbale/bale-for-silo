using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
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
/// The debug switch `rust-profile-editor` (RustProfileEditorSwitch): native/bale-ui draws New profile and Edit profile
/// (the title, the PIN / Kids profile / Maximum rating / Libraries rows, Save and Delete profile, the card with the
/// name and "Change picture", the description) in a host over the page, with the sign-in pages' view. Rust also draws
/// and edits the name field (RustTextFields); NameBox stays as its invisible twin, moved onto that place, and keeps the
/// name. The rest of the XAML page stays built, invisible, and keeps every action. Loading, the option panels, the PIN pad and the delete dialog stay XAML.
/// </summary>
public sealed partial class ProfileEditorPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    // What each Rust item is: the XAML control or button row it stands for, null for text.
    private readonly List<object?> _rustItems = [];
    private readonly TranslateTransform _rustNameShift = new();
    private readonly RustAvatarPicture _rustPicture = new();
    private Windows.Foundation.Rect? _rustNamePlace;
    private double? _rustTop;
    private bool _rustWatching, _rustQueued;
    private RustTextFields? _rustFields;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private bool RustWanted => RustProfileEditorSwitch.Enabled && _active && LoadingTiles.Visibility != Visibility.Visible;

    /// <summary>Opens or closes the Rust page as the switch and the page are now, then sends the page.</summary>
    private void SyncRust()
    {
        WatchRust();
        if (_rust is { IsOpen: false }) CloseRust();
        if (!RustWanted)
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
                    // Back on the host with Rust's focus on Name (Focus events say only moves): typing goes there.
                    if (_rust is not null && _rustFields is { Active: null } fields && ReferenceEquals(_lastFocus, NameBox))
                        fields.Focus(fields.Find(NameBox));
                };
                _rustHost.LostFocus += (_, _) =>
                {
                    _rust?.SetFocused(false);
                    // Focus left the Rust page (the top bar, a panel, a dialog): the name no longer types.
                    if (_rustHost.FocusState == FocusState.Unfocused) _rustFields?.Focus(null);
                };
                // Under the name box's layout root (EditorLayout comes after it), the panels and dialogs.
                Root.Children.Insert(Root.Children.IndexOf(EditorLayout), _rustHost);
                _rustFields = MakeRustFields(_rustHost);
                _keyboard.Typing = () => _rustFields?.Active?.Twin;
            }
            _rustHost.Visibility = Visibility.Visible;
            var compositor = Window.Current.Compositor;
            _rustContainer = compositor.CreateContainerVisual();
            _rust = RustUi.OpenSignIn(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight,
                PixelScale, OnRustEvent);
            if (_rust is null)
            {
                CloseRust();
                return;
            }
            ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
            ShowXaml(false);
            _rustFields?.Attach(_rust);
            _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
            // The name box kept focus from the XAML page (loading ended): its Rust field takes it.
            if (ReferenceEquals(FocusManager.GetFocusedElement(), NameBox)) _rustFields?.TryFocus(NameBox);
            EditorLayout.LayoutUpdated += OnRustLayoutUpdated;
            Application.Current.Suspending += OnRustSuspending;
            Application.Current.Resuming += OnRustResuming;
        }
        SendRust();
    }

    private sealed record RustChoice(SettingsPickerModel Model, string Hint, Action<string> Select,
        Func<string, bool>? IsChecked);

    private RustChoice? _rustChoice;
    private Border? _rustChoiceLayer;
    private ContainerVisual? _rustChoiceVisual;
    private UIElement? _rustChoiceFocusRoot;
    private bool _rustChoiceBackPressed;

    private bool OpenRustChoice(Control origin, SettingsPickerModel model, string hint, Action<string> select,
        Func<string, bool>? isChecked)
    {
        if (_rust is not { IsOpen: true } rust || _rustHost is not { } host || model.Options.Count == 0
            || RustPlace(origin) is not { } place) return false;
        if (_rustChoiceLayer is null)
        {
            _rustChoiceLayer = new Border { IsHitTestVisible = false };
            Root.Children.Insert(Root.Children.IndexOf(PinPrompt), _rustChoiceLayer);
        }
        var visual = Window.Current.Compositor.CreateContainerVisual();
        if (!rust.SetSignInChoice(RustSettingsRows.ChoiceJson(model, hint, isChecked: isChecked), visual))
        {
            visual.Dispose();
            return false;
        }
        _lastFocus = origin;
        var choice = new RustChoice(model, hint, select, isChecked);
        _rustChoice = choice;
        _rustChoiceVisual = visual;
        ElementCompositionPreview.SetElementChildVisual(_rustChoiceLayer, visual);
        _rustChoiceFocusRoot = Window.Current.Content;
        if (_rustChoiceFocusRoot is not null) _rustChoiceFocusRoot.GettingFocus += HoldRustChoiceFocus;
        Root.PreviewKeyUp += OnRustChoiceKeyUp;
        rust.FocusSignIn(place.Item, place.Index);
        FocusRetry.Until(this, () => !ReferenceEquals(_rustChoice, choice)
            || host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused);
        return true;
    }

    private void HoldRustChoiceFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (_rustHost is { } host && !SettingsInput.IsWithin(args.NewFocusedElement, host) &&
            !args.TrySetNewFocusedElement(host)) args.Cancel = true;
    }

    private bool OnRustChoiceKeyDown(KeyRoutedEventArgs args)
    {
        if (_rustChoice is null) return false;
        if (SettingsInput.IsBack(args.Key))
        {
            if (!args.KeyStatus.WasKeyDown) _rustChoiceBackPressed = true;
            args.Handled = true;
        }
        else if (args.Key == VirtualKey.Tab) args.Handled = true;
        return true;
    }

    private void OnRustChoiceKeyUp(object sender, KeyRoutedEventArgs args)
    {
        if (!SettingsInput.IsBack(args.Key)) return;
        args.Handled = true;
        if (_rustChoiceBackPressed) CloseRustChoice();
    }

    private bool CloseRustChoice(bool refresh = true)
    {
        if (_rustChoice is null) return false;
        _rustChoice = null;
        _rustChoiceBackPressed = false;
        Root.PreviewKeyUp -= OnRustChoiceKeyUp;
        if (_rustChoiceFocusRoot is not null) _rustChoiceFocusRoot.GettingFocus -= HoldRustChoiceFocus;
        _rustChoiceFocusRoot = null;
        _rust?.CloseSignInChoice();
        ElementCompositionPreview.SetElementChildVisual(_rustChoiceLayer!, null);
        _rustChoiceVisual?.Dispose();
        _rustChoiceVisual = null;
        if (refresh) SendRust();
        return true;
    }

    private void OnRustLayoutUpdated(object? sender, object e) => PlaceRust();

    private void CloseRust()
    {
        if (_rustHost is null || _rust is null) return;
        var hadFocus = _rustHost.FocusState != FocusState.Unfocused;
        CloseRustChoice(refresh: false);
        EditorLayout.LayoutUpdated -= OnRustLayoutUpdated;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        _rustFields?.Detach();
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        _rustItems.Clear();
        _rustNamePlace = null;
        _rustPicture.Show(null, SendRust);
        _rustTop = null;
        ShowXaml(true);
        // Focus that was on the Rust page goes to its XAML twin.
        if (hadFocus && _active && _lastFocus is { Visibility: Visibility.Visible } twin) twin.Focus(FocusState.Programmatic);
    }

    /// <summary>The XAML page shows (Rust closed) or stays laid out but invisible, but for the name box.</summary>
    private void ShowXaml(bool show)
    {
        var opacity = show ? 1 : 0;
        foreach (var child in Form.Children)
            if (!ReferenceEquals(child, NameField)) child.Opacity = opacity;
        CardName.Opacity = ChangePictureButton.Opacity = Description.Opacity = opacity;
        Card.Background = show ? PillChrome.Brush(LayoutColors.PanelSurface) : null;
        _rustNameShift.X = _rustNameShift.Y = 0;
        NameField.RenderTransform = show ? null : _rustNameShift;
        // Rust draws the name field there: the pill, ring and icon here stay invisible with the text box.
        NameField.Opacity = opacity;
        PictureHost.Opacity = opacity;
    }

    /// <summary>Sends the page again, once, after the XAML page changed what it shows (a value, the description).</summary>
    private void WatchRust()
    {
        if (_rustWatching) return;
        _rustWatching = true;
        void Queue(DependencyObject sender, DependencyProperty property)
        {
            if (_rustQueued || (_rust is null && !RustWanted)) return;
            _rustQueued = true;
            _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
            {
                _rustQueued = false;
                SyncRust();
            });
        }
        foreach (var text in new[] { Title, CardName, Description, _pinValue, _kidsValue, _ratingValue, _librariesValue })
            text.RegisterPropertyChangedCallback(TextBlock.TextProperty, Queue);
        Description.RegisterPropertyChangedCallback(TextBlock.ForegroundProperty, Queue);
        foreach (var element in new UIElement[] { DeleteButton, SaveButton, LoadingTiles })
            element.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, Queue);
        foreach (var button in new[] { SaveButton, ChangePictureButton })
            button.RegisterPropertyChangedCallback(AutomationProperties.NameProperty, Queue);
        // The first open can come before layout (RestoreFocus from OnNavigatedTo, Root 0x0) and fails: it is tried
        // again once the page has a size, not left to whatever watched value happens to change next.
        Root.SizeChanged += (_, _) =>
        {
            if (_rust is null && RustWanted) Queue(Root, FrameworkElement.WidthProperty);
        };
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private Button[] RustRows => [PinRow, KidsRow, RatingRow, LibrariesRow];

    private Button[] VisibleActions => FormActions.Children.OfType<Button>().Where(b => b.Visibility == Visibility.Visible).ToArray();

    private TextBlock ValueOf(Button row) =>
        row == PinRow ? _pinValue : row == KidsRow ? _kidsValue : row == RatingRow ? _ratingValue : _librariesValue;

    /// <summary>The page as the XAML page has it now.</summary>
    private async void RefreshRustPicture()
    {
        await Dispatcher.RunIdleAsync(_ => SendRust());
    }

    private void SendRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        host.Title = Title.Text;
        _rustItems.Clear();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("items");
            void Item(string kind, string gap, object? control, Action<Utf8JsonWriter> more)
            {
                json.WriteStartObject();
                json.WriteString("kind", kind);
                json.WriteString("gap", gap);
                // OnFormPreviewKeyDown: a move up or down lands on a row's first control.
                if (control is not null) json.WriteNumber("entry", 0);
                more(json);
                json.WriteEndObject();
                _rustItems.Add(control);
            }
            Item("title", "", null, j => j.WriteString("text", Title.Text));
            Item("field", "l", NameBox, j => j.WriteString("name", NameBox.PlaceholderText));
            foreach (var row in RustRows)
                Item("row", "s", row, j =>
                {
                    j.WriteString("name", AutomationProperties.GetName(row));
                    j.WriteString("value", ValueOf(row).Text);
                    if (row == KidsRow) j.WriteBoolean("chevron", false);
                });
            Item("buttons", "l", FormActions, j =>
            {
                j.WriteStartArray("buttons");
                foreach (var button in VisibleActions)
                {
                    j.WriteStartObject();
                    // PillButton.Labelled moved the label into its own text block; the button's name keeps it.
                    j.WriteString("label", AutomationProperties.GetName(button));
                    j.WriteBoolean("ready", button != SaveButton || !string.IsNullOrWhiteSpace(_form.Name));
                    if (button == DeleteButton) j.WriteBoolean("destructive", true);
                    j.WriteEndObject();
                }
                j.WriteEndArray();
            });
            json.WriteEndArray();
            _rustPicture.Show(_pictureUrl, RefreshRustPicture);
            json.WriteStartObject("side");
            _rustPicture.Write(json, ProfileAvatarPresets.PreviewTint(_form.Name, _form.EffectiveAvatar),
                string.IsNullOrWhiteSpace(_form.Name) ? string.Empty : _form.Name[..1].ToUpperInvariant());
            json.WriteString("name", CardName.Text);
            json.WriteString("button", AutomationProperties.GetName(ChangePictureButton));
            if (string.IsNullOrWhiteSpace(_form.Name)) json.WriteBoolean("placeholder", true);
            json.WriteEndObject();
            if (!string.IsNullOrEmpty(Description.Text))
            {
                json.WriteStartObject("description");
                json.WriteString("text", Description.Text);
                json.WriteBoolean("error", _error is not null);
                json.WriteEndObject();
            }
            if (RustFormTop() is { } top) json.WriteNumber("top", top);
            json.WriteEndObject();
        }
        rust.SetSignIn(Encoding.UTF8.GetString(stream.ToArray()));
        // Enabled and Select opening the keyboard follow the page.
        _rustFields?.Sync();
    }

    /// <summary>The XAML form's first line, in the host's units (null before layout).</summary>
    private double? RustFormTop()
    {
        if (_rustHost is null || Form.ActualHeight <= 0) return null;
        _rustTop = Math.Round(Title.TransformToVisual(_rustHost).TransformPoint(new Windows.Foundation.Point(0, 0)).Y, 2);
        return _rustTop;
    }

    private (int Item, int Index)? RustPlace(Control control)
    {
        if (ReferenceEquals(control, ChangePictureButton)) return (_rustItems.Count, 0);
        for (var k = 0; k < _rustItems.Count; k++)
        {
            if (ReferenceEquals(_rustItems[k], control)) return (k, 0);
            if (ReferenceEquals(_rustItems[k], FormActions) && Array.IndexOf(VisibleActions, control) is var j and >= 0) return (k, j);
        }
        return null;
    }

    private Control? RustControl(int item, int index) =>
        item == _rustItems.Count ? ChangePictureButton
        : _rustItems.ElementAtOrDefault(item) switch
        {
            Control control => control,
            FlowRow => VisibleActions.ElementAtOrDefault(index),
            _ => null,
        };

    /// <summary>
    /// RestoreFocus's way while the Rust page is open: focus on the remembered control in Rust (Back from the picture
    /// page returns to Change picture). The name box is XAML and takes focus the XAML way.
    /// </summary>
    private bool FocusRust()
    {
        if (_rust is not { } rust || _rustHost is not { } host || LoadingTiles.Visibility == Visibility.Visible) return false;
        if (_lastFocus is not { Visibility: Visibility.Visible } last || ReferenceEquals(last, NameBox)) return false;
        if (RustPlace(last) is not { } place) return false;
        rust.FocusSignIn(place.Item, place.Index);
        FocusRetry.Until(EditorLayout, () => !IsCurrent || PinPrompt.IsOpen || DeletePrompt.IsOpen || _options.IsOpen
            || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    /// <summary>
    /// The name field as Rust draws it (ui-pages.md B.2 item 10: item 9's field with `user`; MaxLength 200 from the
    /// XAML box). Left and Right move the caret only while the keyboard is up, as OnFormPreviewKeyDown left them to the
    /// text box; otherwise they move on the page.
    /// </summary>
    private RustTextFields MakeRustFields(RustGridHost host)
    {
        var fields = new RustTextFields(host);
        fields.Add(new RustTextFields.Field { Id = "name", Twin = NameBox, Icon = "user", Scope = "text", Caret = "keyboard", Opens = () => !IsBusy });
        fields.Activating += field =>
        {
            // Focus asked for on the name box (RestoreFocus): Name's row on the Rust page.
            if (_rust is { } rust && RustPlace(field.Twin) is { } place) rust.FocusSignIn(place.Item, place.Index);
            fields.Focus(field);
        };
        // OnFormPreviewKeyDown's Enter with the keyboard up: the keyboard closes; the name stays as typed.
        fields.Submitted += _ => _keyboard.Hide();
        return fields;
    }

    /// <summary>A control's focus: the Rust field for the name box while Rust draws it, else the control itself.</summary>
    private bool FocusTwin(Control control) => _rustFields?.TryFocus(control) ?? control.Focus(FocusState.Programmatic);

    /// <summary>Focus that lands on an invisible XAML control moves to the same control on the Rust page.</summary>
    private void RedirectRustFocus()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return;
        if (FocusManager.GetFocusedElement() is not Control control || ReferenceEquals(control, NameBox)) return;
        if (RustPlace(control) is not { } place) return;
        rust.FocusSignIn(place.Item, place.Index);
        host.Focus(FocusState.Programmatic);
    }

    /// <summary>OnFormPreviewKeyDown's first step: arrows in the name box move on the Rust page.</summary>
    private bool RustFieldKey(KeyRoutedEventArgs args)
    {
        if (_rust is not { } rust || _keyboard.IsVisible || !ReferenceEquals(FocusManager.GetFocusedElement(), NameBox)) return false;
        if (SettingsInput.VerticalStep(args.Key) == 0 && SettingsInput.HorizontalStep(args.Key) == 0) return false;
        args.Handled = true;
        if (rust.Key(args.OriginalKey, down: true, args.KeyStatus.WasKeyDown) == RustUi.KeyReply.LeaveUp)
            BackBar.FocusFrom(NameBox);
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
            // LeaveBack: the page's own Back (OnBack) takes the key; it never saves.
        }
    }

    private void OnRustEvent(RustUi.SignInEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null) return;
        switch (kind)
        {
            case RustUi.SignInEventKind.ChoiceFocus when _rustChoice is not null:
                _rustHost?.FocusChanged(-1, text);
                break;
            case RustUi.SignInEventKind.ChoiceChosen when _rustChoice is { } choice
                && first >= 0 && first < choice.Model.Options.Count:
                if (choice.IsChecked is null) CloseRustChoice(refresh: false);
                choice.Select(choice.Model.Options[first].Id);
                if (ReferenceEquals(_rustChoice, choice))
                    _rust.SetSignInChoice(RustSettingsRows.ChoiceJson(choice.Model, choice.Hint, isChecked: choice.IsChecked));
                else SyncRust();
                break;
            case RustUi.SignInEventKind.Field:
            case RustUi.SignInEventKind.Picture:
                using (var place = JsonDocument.Parse(text))
                {
                    var r = place.RootElement.EnumerateArray().Select(v => v.GetDouble()).ToArray();
                    var rect = new Windows.Foundation.Rect(r[0], r[1], r[2], r[3]);
                    if (kind == RustUi.SignInEventKind.Field) _rustNamePlace = rect;
                }
                PlaceRust();
                break;
            case RustUi.SignInEventKind.Focus:
                if (_rustChoice is not null) return;
                if (RustControl(first, second) is not { } control) return;
                // As OnFormGotFocus: the description follows focus, and Left from the card returns here.
                _lastFocus = control;
                if (!ReferenceEquals(control, ChangePictureButton)) _lastInColumn = control;
                ShowDescription();
                if (ReferenceEquals(control, NameBox))
                {
                    // Rust's focus reached Name: typing goes there; the host keeps focus.
                    if (_rustHost is { FocusState: FocusState.Unfocused } nameHost && !_options.IsOpen && !PinPrompt.IsOpen && !DeletePrompt.IsOpen)
                        nameHost.Focus(FocusState.Programmatic);
                    _rustFields?.Focus(_rustFields.Find(NameBox));
                }
                else
                {
                    _rustFields?.Focus(null);
                    // A value said again while a panel or dialog is open leaves focus there.
                    if (_rustHost is { FocusState: FocusState.Unfocused } host && !_options.IsOpen && !PinPrompt.IsOpen && !DeletePrompt.IsOpen)
                        host.Focus(FocusState.Programmatic);
                    _rustHost?.FocusChanged(-1, text);
                }
                break;
            case RustUi.SignInEventKind.Chosen:
                if (_rustChoice is not null || PinPrompt.IsOpen || DeletePrompt.IsOpen || _options.IsOpen || RustControl(first, second) is not { } chosen) return;
                if (ReferenceEquals(chosen, NameBox))
                {
                    // Select reaches the page only when the field can't open the keyboard (busy).
                    FocusTwin(NameBox);
                    if (!IsBusy) _rustFields?.ShowKeyboard();
                }
                else if (chosen is Button button && button.IsEnabled)
                {
                    // The button's own Click, as a press on the XAML page would raise it (Save saves, Delete asks first).
                    new ButtonAutomationPeer(button).Invoke();
                    SyncRust();
                }
                break;
        }
    }

    /// <summary>Moves the name box onto its Rust place; the column follows the XAML form's top.</summary>
    private void PlaceRust()
    {
        if (_rust is null || _rustHost is null) return;
        var before = _rustTop;
        if (RustFormTop() is { } now && (before is null || Math.Abs(now - before.Value) > 0.5)) SendRust();
        Move(NameField, _rustNameShift, _rustNamePlace);
        SyncRustFields();

        void Move(FrameworkElement element, TranslateTransform shift, Windows.Foundation.Rect? place)
        {
            if (place is not { } to || element.ActualWidth <= 0) return;
            var at = element.TransformToVisual(_rustHost).TransformPoint(new Windows.Foundation.Point(0, 0));
            // Centre the element in its Rust bounds.
            double x = to.X + (to.Width - element.ActualWidth) / 2 - (at.X - shift.X), y = to.Y - (at.Y - shift.Y);
            if (Math.Abs(x - shift.X) > 0.5) shift.X = x;
            if (Math.Abs(y - shift.Y) > 0.5) shift.Y = y;
        }
    }

    /// <summary>The name field is drawn where its twin now is.</summary>
    private void SyncRustFields() => _rustFields?.Sync();
}
