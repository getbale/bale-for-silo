using Bale.Xbox.Services;
using Windows.System;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>
/// Explicit selection opens the IME; closing restores the field surface. Built over the shared
/// SkylineModalDialog shell. The profile form's Name and PIN use <see cref="Show"/>; Rename Server
/// uses <see cref="ShowText"/> with its own title, label and confirm.
/// </summary>
public sealed partial class ProfileTextDialog : UserControl
{
    private Control? _opener;
    private InputPane? _keyboard;
    private bool _pin;

    public bool IsOpen => Dialog.IsOpen;
    public event Action<string>? Confirmed;
    private Control Field => _pin ? PinInput : NameInput;

    public ProfileTextDialog()
    {
        InitializeComponent();
        Dialog.AllowBackspaceInBody = true;
        Dialog.SecondaryClicked += OnDialogConfirm;
        Dialog.Dismissed += OnDialogDismissed;
        Unloaded += (_, _) => Hide(restoreFocus: false);
    }

    public void Show(string value, bool pin) =>
        Open(pin ? "Profile PIN" : "Profile Name", "Profile name", "Done", value, pin);

    private void Open(string title, string label, string confirmLabel, string value, bool pin)
    {
        Hide(restoreFocus: false);
        _opener = FocusManager.GetFocusedElement() as Control;
        _pin = pin;
        NameInput.Header = label;
        NameInput.Visibility = pin ? Visibility.Collapsed : Visibility.Visible;
        PinInput.Visibility = pin ? Visibility.Visible : Visibility.Collapsed;
        if (pin) PinInput.Password = value; else NameInput.Text = value;
        UpdateConfirm();
        _keyboard = InputPane.GetForCurrentView();
        _keyboard.Showing += OnKeyboardShowing;
        _keyboard.Hiding += OnKeyboardHiding;
        Dialog.CustomInitialFocus = Field;
        IsHitTestVisible = true;
        Dialog.ShowModal(
            title: title,
            message: null,
            primaryLabel: "Cancel",
            secondaryLabel: confirmLabel,
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true,
            secondaryDismisses: false);
        FocusRetry.Until(this, () =>
        {
            if (!IsOpen) return true;
            if (!Field.Focus(FocusState.Programmatic)) return false;
            // The opener was selected; merely focusing Name/PIN in the form never reaches this call.
            _keyboard?.TryShow();
            return true;
        });
    }

    public void Hide(bool restoreFocus = true)
    {
        var wasOpen = IsOpen;
        Dialog.Hide();
        Cleanup(wasOpen, restoreFocus);
    }

    public bool Dismiss() => Dialog.Dismiss();

    private void Cleanup(bool wasOpen, bool restoreFocus)
    {
        IsHitTestVisible = false;
        if (_keyboard is { } keyboard)
        {
            keyboard.Showing -= OnKeyboardShowing;
            keyboard.Hiding -= OnKeyboardHiding;
            if (wasOpen) keyboard.TryHide();
        }
        _keyboard = null;
        Dialog.ScrimPadding = new Thickness(0);
        var opener = _opener;
        _opener = null;
        if (wasOpen && restoreFocus && opener is not null)
        {
            FocusRetry.Until(opener, () => IsOpen || opener.Focus(FocusState.Programmatic));
        }
        PinInput.Password = string.Empty;
    }

    private void OnKeyboardShowing(InputPane sender, InputPaneVisibilityEventArgs args)
    {
        Dialog.ScrimPadding = new Thickness(0, 0, 0, args.OccludedRect.Height);
        args.EnsuredFocusedElementInView = true;
    }

    private void OnKeyboardHiding(InputPane sender, InputPaneVisibilityEventArgs args) => Dialog.ScrimPadding = new Thickness(0);
    private void OnTextChanged(object sender, TextChangedEventArgs args) => UpdateConfirm();
    private void OnPasswordChanged(object sender, RoutedEventArgs args) => UpdateConfirm();

    private void UpdateConfirm()
    {
        Dialog.SecondaryActionEnabled = _pin || !string.IsNullOrWhiteSpace(NameInput.Text);
    }

    private void OnFieldPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (args.Key == VirtualKey.Enter && ReferenceEquals(FocusManager.GetFocusedElement(), Field))
        {
            args.Handled = true;
            ConfirmFromField();
        }
    }

    private void OnDialogDismissed() => Cleanup(wasOpen: true, restoreFocus: true);

    private void OnDialogConfirm()
    {
        var value = _pin ? PinInput.Password : NameInput.Text.Trim();
        Cleanup(wasOpen: true, restoreFocus: true);
        Confirmed?.Invoke(value);
    }

    private void ConfirmFromField()
    {
        if (!IsOpen || !Dialog.SecondaryActionEnabled) return;
        var value = _pin ? PinInput.Password : NameInput.Text.Trim();
        Dialog.Hide();
        Cleanup(wasOpen: true, restoreFocus: true);
        Confirmed?.Invoke(value);
    }
}
