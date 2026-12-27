using System.Text;
using System.Text.Json;
using Bale.Core.Profiles;
using Bale.Core.Settings;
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
/// The profile editor as native/bale-ui draws it, with the sign-in pages' view: the title, the name field (Rust draws
/// and edits it, RustTextFields; NameBox is its invisible twin, kept on its place), the PIN / Kids profile / Maximum
/// rating / Libraries rows, Save and Delete profile, the card with the picture, the name and "Change picture", the
/// description, the choice panels; while the profile loads, the skeleton. Rust places the column itself, above the
/// on-screen keyboard (the page sends the keyboard's covered height).
/// </summary>
public sealed partial class ProfileEditorPage
{
    /// <summary>What a Rust control stands for.</summary>
    private enum EditorTarget { Name, Pin, Kids, Rating, Libraries, Save, Delete, ChangePicture }

    // The items as sent: 0 the title, 1 the name field, 2–5 the rows, 6 the buttons; the side control is item 7.
    private const int NameItem = 1, FirstRowItem = 2, ButtonsItem = 6, SideItem = 7;
    private static readonly EditorTarget[] Rows = [EditorTarget.Pin, EditorTarget.Kids, EditorTarget.Rating, EditorTarget.Libraries];

    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private readonly RustAvatarPicture _rustPicture = new();
    private RustTextFields? _rustFields;
    private bool _rustEventsAttached;
    private bool _rustWaitingForSize;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, RestoreFocus);
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) =>
        {
            _rust?.SetFocused(true);
            // Back on the host with Rust's focus on Name (Focus events say only moves): typing goes there.
            if (_rust is not null && _rustFields is { Active: null } fields && _lastFocus == EditorTarget.Name)
                fields.Focus(fields.Find(NameBox));
        };
        Host.LostFocus += (_, _) =>
        {
            _rust?.SetFocused(false);
            // Focus left the Rust page (the top bar, a dialog): the name no longer types.
            if (Host.FocusState == FocusState.Unfocused) _rustFields?.Focus(null);
        };
        Root.PreviewKeyDown += (_, args) => OnRustChoiceKeyDown(args);
        // As Search's field (SearchField): laid out, invisible, and keeps the text; collapsed until Rust places it on its
        // field, so RustTextFields never draws the field at the canvas corner.
        NameBox.Opacity = 0;
        NameBox.Visibility = Visibility.Collapsed;
        _rustFields = MakeRustFields(Host);
        _keyboard.Typing = () => _rustFields?.Active?.Twin;
        // The name field is drawn where its twin is: the twin's moves go to Rust.
        FieldLayer.LayoutUpdated += (_, _) => _rustFields?.Sync();
    }

    /// <summary>While the profile loads, the Rust page shows its skeleton and the name can't be typed.</summary>
    private void SetLoading(bool loading)
    {
        _loading = loading;
        NameBox.IsEnabled = !loading;
        SendRust();
    }

    /// <summary>Opens the Rust page once the page has a size, then sends the page.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown || _rust is not null)
        {
            SendRust();
            return;
        }
        if (Root.ActualWidth < 1 || Root.ActualHeight < 1)
        {
            // Called from OnNavigatedTo before layout: open on the first real size; only a real open failure shows
            // the failure state.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        var container = _rustContainer;
        _rust = RustPageFailure.Open(() => RustUi.OpenSignIn(compositor, container, (float)Root.ActualWidth,
            (float)Root.ActualHeight, PixelScale, OnRustEvent));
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
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (_active) RestoreFocus();
    }

    private sealed record RustChoice(SettingsPickerModel Model, string Hint, Action<string> Select,
        Func<string, bool>? IsChecked);

    private RustChoice? _rustChoice;
    private Border? _rustChoiceLayer;
    private ContainerVisual? _rustChoiceVisual;
    private UIElement? _rustChoiceFocusRoot;
    private bool _rustChoiceBackPressed;

    /// <summary>The choice panel for a row (PIN, Maximum rating, Libraries), drawn by Rust over the page.</summary>
    private bool OpenRustChoice(EditorTarget origin, SettingsPickerModel model, string hint, Action<string> select,
        Func<string, bool>? isChecked)
    {
        if (_rust is not { IsOpen: true } rust || model.Options.Count == 0 || RustPlace(origin) is not { } place)
        {
            Log.Info($"Profile editor choice unavailable row={origin}");
            return false;
        }
        if (_rustChoiceLayer is null)
        {
            _rustChoiceLayer = new Border { IsHitTestVisible = false };
            Root.Children.Insert(Root.Children.IndexOf(PinPrompt), _rustChoiceLayer);
        }
        var visual = Window.Current.Compositor.CreateContainerVisual();
        if (!rust.SetSignInChoice(RustSettingsRows.ChoiceJson(model, hint, isChecked: isChecked), visual))
        {
            visual.Dispose();
            Log.Info($"Profile editor choice failed to open row={origin}");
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
            || Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused);
        return true;
    }

    private void HoldRustChoiceFocus(UIElement sender, GettingFocusEventArgs args)
    {
        if (!SettingsInput.IsWithin(args.NewFocusedElement, Host) && !args.TrySetNewFocusedElement(Host)) args.Cancel = true;
    }

    private void OnRustChoiceKeyDown(KeyRoutedEventArgs args)
    {
        if (_rustChoice is null) return;
        if (SettingsInput.IsBack(args.Key))
        {
            if (!args.KeyStatus.WasKeyDown) _rustChoiceBackPressed = true;
            args.Handled = true;
        }
        else if (args.Key == Windows.System.VirtualKey.Tab) args.Handled = true;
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
        if (_rustChoiceLayer is not null) ElementCompositionPreview.SetElementChildVisual(_rustChoiceLayer, null);
        _rustChoiceVisual?.Dispose();
        _rustChoiceVisual = null;
        if (refresh) SendRust();
        return true;
    }

    private void CloseRust()
    {
        CloseRustChoice(refresh: false);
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
        NameBox.Visibility = Visibility.Collapsed;
        _rustPicture.Show(null, SendRust);
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private static string RowName(EditorTarget row) => row switch
    {
        EditorTarget.Pin => "PIN",
        EditorTarget.Kids => "Kids profile",
        EditorTarget.Rating => "Maximum rating",
        _ => "Libraries",
    };

    /// <summary>Save, and Delete profile when the profile can be deleted.</summary>
    private EditorTarget[] Buttons => _canDelete ? [EditorTarget.Save, EditorTarget.Delete] : [EditorTarget.Save];

    private async void RefreshRustPicture()
    {
        await Dispatcher.RunIdleAsync(_ => SendRust());
    }

    /// <summary>The page as it is now.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        Host.Title = Title;
        var named = !string.IsNullOrWhiteSpace(_form.Name);
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("items");
            void Item(string kind, string gap, bool control, Action<Utf8JsonWriter> more)
            {
                json.WriteStartObject();
                json.WriteString("kind", kind);
                json.WriteString("gap", gap);
                // A move up or down lands on a row's first control.
                if (control) json.WriteNumber("entry", 0);
                more(json);
                json.WriteEndObject();
            }
            Item("title", "", false, j => j.WriteString("text", Title));
            Item("field", "l", true, j => j.WriteString("name", NameBox.PlaceholderText));
            for (var k = 0; k < Rows.Length; k++)
            {
                var row = Rows[k];
                Item("row", "s", true, j =>
                {
                    j.WriteString("name", RowName(row));
                    j.WriteString("value", _values.GetValueOrDefault(row, string.Empty));
                    if (row == EditorTarget.Kids) j.WriteBoolean("chevron", false);
                });
            }
            Item("buttons", "l", true, j =>
            {
                j.WriteStartArray("buttons");
                foreach (var button in Buttons)
                {
                    j.WriteStartObject();
                    j.WriteString("label", button == EditorTarget.Save ? _saveText : "Delete profile");
                    j.WriteBoolean("ready", button != EditorTarget.Save || named);
                    if (button == EditorTarget.Delete) j.WriteBoolean("destructive", true);
                    j.WriteEndObject();
                }
                j.WriteEndArray();
            });
            json.WriteEndArray();
            _rustPicture.Show(_pictureUrl, RefreshRustPicture);
            json.WriteStartObject("side");
            _rustPicture.Write(json, ProfileAvatarPresets.PreviewTint(_form.Name, _form.EffectiveAvatar),
                named ? _form.Name[..1].ToUpperInvariant() : string.Empty);
            json.WriteString("name", named ? _form.Name : "Name");
            json.WriteString("button", "Change picture");
            if (!named) json.WriteBoolean("placeholder", true);
            json.WriteEndObject();
            if (!string.IsNullOrEmpty(_description))
            {
                json.WriteStartObject("description");
                json.WriteString("text", _description);
                json.WriteBoolean("error", _error is not null);
                json.WriteEndObject();
            }
            if (_loading) json.WriteBoolean("loading", true);
            json.WriteEndObject();
        }
        rust.SetSignIn(Encoding.UTF8.GetString(stream.ToArray()));
        // Enabled and Select opening the keyboard follow the page.
        _rustFields?.Sync();
    }

    private static (int Item, int Index)? RustPlace(EditorTarget target) => target switch
    {
        EditorTarget.Name => (NameItem, 0),
        EditorTarget.Pin => (FirstRowItem, 0),
        EditorTarget.Kids => (FirstRowItem + 1, 0),
        EditorTarget.Rating => (FirstRowItem + 2, 0),
        EditorTarget.Libraries => (FirstRowItem + 3, 0),
        EditorTarget.Save => (ButtonsItem, 0),
        EditorTarget.Delete => (ButtonsItem, 1),
        _ => (SideItem, 0),
    };

    private EditorTarget? RustTarget(int item, int index) => item switch
    {
        NameItem => EditorTarget.Name,
        >= FirstRowItem and < ButtonsItem => Rows[item - FirstRowItem],
        ButtonsItem when index >= 0 && index < Buttons.Length => Buttons[index],
        SideItem => EditorTarget.ChangePicture,
        _ => null,
    };

    /// <summary>
    /// The name field as Rust draws it (ui-pages.md B.2 item 10: item 9's field with `user`; MaxLength 200 from the
    /// text box). Left and Right move the caret only while the keyboard is up; otherwise they move on the page.
    /// </summary>
    private RustTextFields MakeRustFields(RustGridHost host)
    {
        var fields = new RustTextFields(host);
        fields.Add(new RustTextFields.Field { Id = "name", Twin = NameBox, Icon = "user", Scope = "text", Caret = "keyboard", Opens = () => !IsBusy && !_loading });
        fields.Activating += field =>
        {
            // Focus asked for on the name box (RestoreFocus): Name's row on the Rust page.
            _rust?.FocusSignIn(NameItem, 0);
            fields.Focus(field);
        };
        // Enter with the keyboard up: the keyboard closes; the name stays as typed.
        fields.Submitted += _ => _keyboard.Hide();
        return fields;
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
            // LeaveBack: the page's own Back (OnBack) takes the key; it never saves.
        }
    }

    private void OnRustEvent(RustUi.SignInEventKind kind, int first, int second, string text)
    {
        if (!_active || _rust is null) return;
        switch (kind)
        {
            case RustUi.SignInEventKind.ChoiceFocus when _rustChoice is not null:
                Host.FocusChanged(-1, text);
                break;
            case RustUi.SignInEventKind.ChoiceChosen when _rustChoice is { } choice
                && first >= 0 && first < choice.Model.Options.Count:
                if (choice.IsChecked is null) CloseRustChoice(refresh: false);
                choice.Select(choice.Model.Options[first].Id);
                if (ReferenceEquals(_rustChoice, choice))
                    _rust.SetSignInChoice(RustSettingsRows.ChoiceJson(choice.Model, choice.Hint, isChecked: choice.IsChecked));
                else SendRust();
                break;
            case RustUi.SignInEventKind.Field when first == NameItem:
                using (var place = JsonDocument.Parse(text))
                {
                    var r = place.RootElement.EnumerateArray().Select(v => v.GetDouble()).ToArray();
                    // The twin sits on the field's place, so the keyboard and RustTextFields find it there.
                    Canvas.SetLeft(NameBox, r[0]);
                    Canvas.SetTop(NameBox, r[1]);
                    NameBox.Width = r[2];
                    NameBox.Height = r[3];
                }
                NameBox.Visibility = Visibility.Visible;
                _rustFields?.Sync();
                break;
            case RustUi.SignInEventKind.Focus:
                if (_rustChoice is not null || RustTarget(first, second) is not { } target) return;
                // The description follows focus.
                _lastFocus = target;
                ShowDescription();
                var free = !PinPrompt.IsOpen && !DeletePrompt.IsOpen;
                if (target == EditorTarget.Name)
                {
                    // Rust's focus reached Name: typing goes there; the host keeps focus.
                    if (Host.FocusState == FocusState.Unfocused && free) Host.Focus(FocusState.Programmatic);
                    _rustFields?.Focus(_rustFields.Find(NameBox));
                }
                else
                {
                    _rustFields?.Focus(null);
                    // A value said again while a dialog is open leaves focus there.
                    if (Host.FocusState == FocusState.Unfocused && free) Host.Focus(FocusState.Programmatic);
                    Host.FocusChanged(-1, text);
                }
                break;
            case RustUi.SignInEventKind.Chosen:
                if (_rustChoice is not null || PinPrompt.IsOpen || DeletePrompt.IsOpen || _loading
                    || RustTarget(first, second) is not { } chosen) return;
                _lastFocus = chosen;
                switch (chosen)
                {
                    case EditorTarget.Name:
                        // Select reaches the page only when the field can't open the keyboard (busy).
                        _rustFields?.TryFocus(NameBox);
                        if (!IsBusy) _rustFields?.ShowKeyboard();
                        break;
                    case EditorTarget.Pin: OnPinClick(); break;
                    case EditorTarget.Kids: OnKidsClick(); break;
                    case EditorTarget.Rating: OnRatingClick(); break;
                    case EditorTarget.Libraries: OnLibrariesClick(); break;
                    case EditorTarget.Save: OnSaveClick(); break;
                    case EditorTarget.Delete: OnDeleteClick(); break;
                    default: OnChangePictureClick(); break;
                }
                SendRust();
                break;
        }
    }
}
