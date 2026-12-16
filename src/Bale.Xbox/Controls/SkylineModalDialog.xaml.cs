using Bale.Core.Detail;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Documents;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

public enum SkylineModalDialogAction
{
    Primary,
    Secondary,
    Destructive,
}

/// <summary>
/// Shared modal dialog matching tvOS TVSettingsConfirmationOverlay (TVSettingsComponents.swift:488-583):
/// 62% black scrim, 15 epx radius, 24/21 epx padding, content-sized card, 130 epx row-style buttons
/// (160 epx when three actions show), 8 epx gap, modal focus boundary, Back-on-release and outside-tap dismiss.
/// </summary>
public sealed partial class SkylineModalDialog : UserControl
{
    /// <summary>TVSettingsComponents.swift:580-582: 260 pt (130 epx) for 1-2 buttons, 320 pt (160 epx) for 3+.</summary>

    public static readonly DependencyProperty BodyContentProperty = DependencyProperty.Register(
        nameof(BodyContent), typeof(object), typeof(SkylineModalDialog), new PropertyMetadata(null, OnBodyContentChanged));

    // Preserve the TvDialog.kt elevation used by the legacy dialog (30dp → 60 blur, 15 offset).

    private readonly Rail _actions;
    private LayoutV2Setup? _layoutV2;
    private UIElement? _focusRoot;
    private bool _backPressed;
    private bool _scrollMessageWithDirections;
    private bool _primaryDismisses = true;
    private bool _secondaryDismisses;
    // The caller closes the dialog itself (Dismiss) once its action succeeds, so a failure can keep it open.
    private bool _secondaryStaysOpen;
    private Control? _initialFocusButton;
#if DEBUG_SERVER
    private SynopsisReaderContent? _rustReader;
    private Action? _rustReturnFocus;
#endif

    public SkylineModalDialog()
    {
        InitializeComponent();
        _actions = Rail.Attach(Actions);
        _actions.Pin = false;
        Unloaded += (_, _) => Hide();
    }

    public object? BodyContent
    {
        get => GetValue(BodyContentProperty);
        set => SetValue(BodyContentProperty, value);
    }

    /// <summary>Optional custom focus target inside <see cref="BodyContent"/> (e.g. a text field).</summary>
    public Control? CustomInitialFocus { get; set; }

    /// <summary>When true, VirtualKey.Back stays with the body control (e.g. text editing) and only Escape/GamepadB dismiss.</summary>
    public bool AllowBackspaceInBody { get; set; }

    /// <summary>Padding applied to the scrim layer (e.g. to lift the card above the on-screen keyboard).</summary>
    public Thickness ScrimPadding
    {
        get => ModalLayer.Padding;
        set => ModalLayer.Padding = value;
    }

    public bool SecondaryActionEnabled
    {
        get => SecondaryButton.IsEnabled;
        set => SecondaryButton.IsEnabled = value;
    }

    public bool IsOpen => ModalLayer.Visibility == Visibility.Visible;

    public event Action? PrimaryClicked;
    public event Action? SecondaryClicked;
    public event Action? DestructiveClicked;
    /// <summary>Alias for <see cref="DestructiveClicked"/> for single-confirm dialogs.</summary>
    public event Action? Confirmed;
    internal event Action? Dismissing;
    public event Action? Dismissed;

    /// <summary>Standard confirmation: Cancel/Close (default, focused) and an optional destructive confirm button.</summary>
    public void Show(string title, string? message, string? confirmLabel = null, string cancelLabel = "Cancel") =>
        ShowModal(
            title: title,
            message: message,
            primaryLabel: cancelLabel,
            destructiveLabel: confirmLabel,
            initialFocus: SkylineModalDialogAction.Primary,
            primaryDismisses: true);

    internal void ShowReader(SynopsisReaderContent content, Action? returnFocus = null) =>
        ShowModalCore(content.Title, content.Synopsis, "Close", null, null, SkylineModalDialogAction.Primary,
            true, false, null, false, true, false, content, returnFocus);

    internal void SetReaderContent(SynopsisReaderContent content)
    {
#if DEBUG_SERVER
        if (_rustReader is not null) _rustReader = content;
#endif
        TitleText.Text = content.Title;
        AutomationProperties.SetName(DialogCard, content.Title);
        if (_layoutV2 is not null)
        {
            SetV2ReaderContent(content);
#if DEBUG_SERVER
            SendRust();
#endif
            return;
        }

        MessageText.Inlines.Clear();
        // TvExpandableSynopsis.kt renders the tagline in italics above the full synopsis.
        AddReaderParagraph(content.Facts);
        AddReaderParagraph(content.Tagline, italic: true);
        AddReaderParagraph(content.Synopsis);
        MessageScroller.Visibility = MessageText.Inlines.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
    }

    private void AddReaderParagraph(string? text, bool italic = false)
    {
        if (string.IsNullOrWhiteSpace(text)) return;
        if (MessageText.Inlines.Count != 0)
        {
            MessageText.Inlines.Add(new LineBreak());
            MessageText.Inlines.Add(new LineBreak());
        }
        var run = new Run { Text = text };
        if (italic) run.FontStyle = Windows.UI.Text.FontStyle.Italic;
        MessageText.Inlines.Add(run);
    }

    public void ShowModal(
        string title,
        string? message = null,
        string primaryLabel = "Cancel",
        string? secondaryLabel = null,
        string? destructiveLabel = null,
        SkylineModalDialogAction initialFocus = SkylineModalDialogAction.Primary,
        bool primaryDismisses = true,
        bool secondaryDismisses = false,
        string? automationName = null,
        bool cancelLast = false,
        bool scrollMessageWithDirections = false,
        bool secondaryStaysOpen = false) =>
        ShowModalCore(title, message, primaryLabel, secondaryLabel, destructiveLabel, initialFocus, primaryDismisses,
            secondaryDismisses, automationName, cancelLast, scrollMessageWithDirections, secondaryStaysOpen, null, null);

    private void ShowModalCore(string title, string? message, string primaryLabel, string? secondaryLabel,
        string? destructiveLabel, SkylineModalDialogAction initialFocus, bool primaryDismisses, bool secondaryDismisses,
        string? automationName, bool cancelLast, bool scrollMessageWithDirections, bool secondaryStaysOpen,
        SynopsisReaderContent? reader, Action? returnFocus)
    {
        Hide();
        TitleText.Text = title;
        MessageText.Inlines.Clear();
        MessageText.ClearValue(TextBlock.TextAlignmentProperty);
        MessageText.Text = message ?? string.Empty;
        MessageScroller.Visibility = string.IsNullOrWhiteSpace(message) ? Visibility.Collapsed : Visibility.Visible;
        MessageScroller.ChangeView(null, 0, null, disableAnimation: true);

        if (cancelLast)
        {
            Actions.Items.Remove(PrimaryButton);
            Actions.Items.Add(PrimaryButton);
        }
        _scrollMessageWithDirections = scrollMessageWithDirections;
        _primaryDismisses = primaryDismisses;
        _secondaryDismisses = secondaryDismisses;
        _secondaryStaysOpen = secondaryStaysOpen;

        PrimaryButton.Content = primaryLabel;
        PrimaryButton.Visibility = Visibility.Visible;

        SecondaryButton.Content = secondaryLabel ?? string.Empty;
        SecondaryButton.Visibility = string.IsNullOrEmpty(secondaryLabel) ? Visibility.Collapsed : Visibility.Visible;

        DestructiveButton.Content = destructiveLabel ?? string.Empty;
        DestructiveButton.Visibility = string.IsNullOrEmpty(destructiveLabel) ? Visibility.Collapsed : Visibility.Visible;

        var visibleButtons = VisibleButtons();
        var tokens = LayoutV2.Tokens;
        var buttonWidth = tokens.DialogButtonWidth(visibleButtons.Length);
        var gap = tokens.GapMedium;
        for (var i = 0; i < visibleButtons.Length; i++)
        {
            visibleButtons[i].Width = buttonWidth;
            visibleButtons[i].Margin = new Thickness(i == 0 ? 0 : gap, 0, 0, 0);
        }

#if DEBUG_SERVER
        RememberRustLabels(visibleButtons);
#endif
        ConfigureV2(visibleButtons);
        AutomationProperties.SetName(DialogCard, automationName ?? title);

        var requestedButton = ButtonFor(initialFocus);
        _initialFocusButton = requestedButton.Visibility == Visibility.Visible ? requestedButton : PrimaryButton;
        _actions.Remembered = _initialFocusButton;

        _backPressed = false;
        _focusRoot = Window.Current.Content;
        if (_focusRoot is not null) _focusRoot.GettingFocus += OnRootGettingFocus;
        ModalLayer.Visibility = Visibility.Visible;
        SurfaceShadow.Attach(ShadowHost, ShadowMask, LayoutV2.FloatingSurfaceShadow);
        IsHitTestVisible = true;
#if DEBUG_SERVER
        _rustReader = returnFocus is not null ? reader : null;
        _rustReturnFocus = returnFocus;
#endif
        if (reader is { } content)
        {
            SetReaderContent(content);
            MessageScroller.UpdateLayout();
            MessageScroller.ChangeView(null, 0, null, disableAnimation: true);
        }

#if DEBUG_SERVER
        if (OpenRust()) return;
#endif
        var focusTarget = CustomInitialFocus ?? _initialFocusButton;
        FocusRetry.Until(this, () => !IsOpen || (focusTarget.Focus(FocusState.Programmatic) && focusTarget.FocusState != FocusState.Unfocused));
    }

    public void Hide()
    {
#if DEBUG_SERVER
        CloseRust();
        _rustReader = null;
        _rustReturnFocus = null;
#endif
        ModalLayer.Visibility = Visibility.Collapsed;
        UiShadow.Detach(ShadowHost);
        IsHitTestVisible = false;
        _backPressed = false;
        _scrollMessageWithDirections = false;
        DetachFocusBoundary();
        _layoutV2?.RollBack();
        _layoutV2 = null;
        if (Actions.Items.IndexOf(PrimaryButton) > 0)
        {
            Actions.Items.Remove(PrimaryButton);
            Actions.Items.Insert(0, PrimaryButton);
        }
    }

    private void DetachFocusBoundary()
    {
        if (_focusRoot is not null) _focusRoot.GettingFocus -= OnRootGettingFocus;
        _focusRoot = null;
    }

    public bool Dismiss()
    {
        if (!IsOpen) return false;
        // Let the caller move focus while the focused dialog button is still in the tree.
        if (Dismissing is { } restoreFocus)
        {
            DetachFocusBoundary();
            restoreFocus();
        }
#if DEBUG_SERVER
        else if (RustShown && _rustReturnFocus is { } returnToOpener)
        {
            DetachFocusBoundary();
            returnToOpener();
        }
#endif
        Hide();
        Dismissed?.Invoke();
        return true;
    }

    public void FocusActions() => _actions.Focus(FocusState.Keyboard);

    private static void OnBodyContentChanged(DependencyObject sender, DependencyPropertyChangedEventArgs args)
    {
        if (sender is not SkylineModalDialog dialog) return;
        dialog.BodyHost.Content = args.NewValue;
        dialog.BodyHost.Visibility = args.NewValue is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private Button ButtonFor(SkylineModalDialogAction action) => action switch
    {
        SkylineModalDialogAction.Secondary => SecondaryButton,
        SkylineModalDialogAction.Destructive => DestructiveButton,
        _ => PrimaryButton,
    };

    internal XamlFocusRouter.Binding RouterActions()
    {
        var binding = XamlFocusRouter.Controls("dialog", VisibleButtons(), named: FocusFallback());
        return binding with { Zone = binding.Zone with { EntryRule = Bale.Core.Browse.FocusEntryRule.Named } };
    }

    private Button[] VisibleButtons() =>
        Actions.Items.OfType<Button>().Where(button => button.Visibility == Visibility.Visible).ToArray();

    private Control FocusFallback() =>
#if DEBUG_SERVER
        RustShown && _rustHost is { } rustHost ? rustHost :
#endif
        CustomInitialFocus ?? _initialFocusButton ?? PrimaryButton;

    private bool IsBackKey(VirtualKey key) => AllowBackspaceInBody
        ? key is VirtualKey.Escape or VirtualKey.GamepadB
        : key is VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB;

    private void OnRootGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (IsOpen && !IsWithin(args.NewFocusedElement) && !args.TrySetNewFocusedElement(FocusFallback()))
            {
                args.Cancel = true;
            }
        }
        catch (Exception ex)
        {
            Log.Error("Modal dialog focus", ex);
        }
    }

    private bool IsWithin(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (ReferenceEquals(node, this)) return true;
        }
        return false;
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (IsBackKey(args.Key))
        {
            // Wait for key release so a held Back cannot dismiss this dialog and also leave the page.
            _backPressed = true;
            args.Handled = true;
        }
        else if (SettingsInput.VerticalStep(args.Key) is var step && step != 0)
        {
#if DEBUG_SERVER
            if (RustShown && _rustReader is not null) return;
#endif
            args.Handled = true;
            if (_scrollMessageWithDirections)
            {
                var offset = Math.Clamp(MessageScroller.VerticalOffset + step * 3 * MessageText.LineHeight,
                    0, MessageScroller.ScrollableHeight);
                MessageScroller.ChangeView(null, offset, null, disableAnimation: true);
            }
            else if (CustomInitialFocus is { } custom)
            {
                if (step < 0) custom.Focus(FocusState.Keyboard);
                else _actions.Focus(FocusState.Keyboard);
            }
        }
        else if (args.Key == VirtualKey.Tab)
        {
            args.Handled = true;
            if (CustomInitialFocus is not null) return;
#if DEBUG_SERVER
            if (RustShown) return;
#endif
            var buttons = VisibleButtons();
            if (buttons.Length == 0) return;
            var tabStep = (Window.Current.CoreWindow.GetKeyState(VirtualKey.Shift) & CoreVirtualKeyStates.Down) != 0 ? -1 : 1;
            var index = Array.FindIndex(buttons, button => button.FocusState != FocusState.Unfocused);
            buttons[Math.Clamp(index + tabStep, 0, buttons.Length - 1)].Focus(FocusState.Keyboard);
        }
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs args)
    {
        if (!IsBackKey(args.Key)) return;
        args.Handled = true;
        if (_backPressed) Dismiss();
    }

    private void OnBackgroundTapped(object sender, TappedRoutedEventArgs args)
    {
        if (!ReferenceEquals(args.OriginalSource, ModalLayer)) return;
        args.Handled = true;
        Dismiss();
    }

    private void OnPrimaryClick(object sender, RoutedEventArgs args)
    {
        if (!IsOpen) return;
        if (_primaryDismisses)
        {
            Dismiss();
            return;
        }
        Hide();
        PrimaryClicked?.Invoke();
    }

    private void OnSecondaryClick(object sender, RoutedEventArgs args)
    {
        if (!IsOpen || SecondaryButton.Visibility != Visibility.Visible) return;
        if (_secondaryStaysOpen)
        {
            SecondaryClicked?.Invoke();
            return;
        }
        if (_secondaryDismisses)
        {
            Dismiss();
            return;
        }
        Hide();
        SecondaryClicked?.Invoke();
    }

    private void OnDestructiveClick(object sender, RoutedEventArgs args)
    {
        if (!IsOpen || DestructiveButton.Visibility != Visibility.Visible) return;
        Hide();
        DestructiveClicked?.Invoke();
        Confirmed?.Invoke();
    }
}
