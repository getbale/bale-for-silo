using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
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
/// The shared modal dialog (ui-components.md B.4; tvOS TVSettingsConfirmationOverlay), drawn by native/bale-ui in the
/// dialog slot over whatever page is open: the scrim, the card, the title, the message (scrolling with Up/Down when
/// asked), the link dialog's QR body, the synopsis reader and up to three buttons. This control keeps the rest: what
/// each button does, Back on release, the focus boundary and focus back to the opener. Focus starts on the button the
/// dialog asks for: the safe one (Cancel, Stay) on a dialog that destroys something. When the drawing can't open, the
/// dialog answers as Back would at once and a toast says so (behavior-spec ST-6a); nothing else draws it.
/// </summary>
public sealed partial class SkylineModalDialog : UserControl
{
    private sealed record Slot(SkylineModalDialogAction Action, string Label);

    private readonly Grid _layer;
    private readonly RustGridHost _host;
    private ContainerVisual? _container;
    private RustDialog? _rust;
    private UIElement? _focusRoot;
    private Slot[] _slots = [];
    private int _focus;
    private string _title = string.Empty;
    private string? _message;
    private bool _open;
    private bool _waitingForSize;
    private bool _backPressed;
    private bool _scrollMessage;
    private bool _primaryDismisses = true;
    private bool _secondaryDismisses;
    // The caller closes the dialog itself (Dismiss) once its action succeeds, so a failure can keep it open.
    private bool _secondaryStaysOpen;
    private SynopsisReaderContent? _reader;
    private Action? _returnFocus;
    private long _opening;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    public SkylineModalDialog()
    {
        IsTabStop = false;
        IsHitTestVisible = false;
        _host = new RustGridHost
        {
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch,
            IsTabStop = true,
            UseSystemFocusVisuals = false,
            XYFocusKeyboardNavigation = XYFocusKeyboardNavigationMode.Disabled,
        };
        _host.KeyDown += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        _host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        _host.GotFocus += (_, _) => _rust?.SetFocused(true);
        _host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _layer = new Grid { Visibility = Visibility.Collapsed };
        _layer.Children.Add(_host);
        _layer.PreviewKeyDown += OnPreviewKeyDown;
        _layer.PreviewKeyUp += OnPreviewKeyUp;
        _layer.SizeChanged += OnLayerSizeChanged;
        Content = _layer;
        Unloaded += (_, _) => Hide();
    }

    /// <summary>The family this dialog belongs to, for the safe answer it logs when it can't open (ST-6a); readers and
    /// link dialogs are told apart by what they show.</summary>
    internal DialogKind Kind { get; set; } = DialogKind.Confirmation;

    public bool IsOpen => _open;

    internal bool RustShown => _rust is { IsOpen: true };

    /// <summary>A link dialog's body (LinkQrDialog sets it before showing): the QR code as SVG and the address.</summary>
    internal (string Svg, string Address)? RustQr { get; set; }

    public event Action? PrimaryClicked;
    public event Action? SecondaryClicked;
    public event Action? DestructiveClicked;
    /// <summary>Alias for <see cref="DestructiveClicked"/> for single-confirm dialogs.</summary>
    public event Action? Confirmed;
    internal event Action? Dismissing;
    public event Action? Dismissed;

    /// <summary>Returns focus to the opener before the dialog closes.</summary>
    internal void SetRustReturnFocus(Action? returnFocus)
    {
        if (IsOpen) _returnFocus = returnFocus;
    }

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
            true, false, false, false, false, content, returnFocus);

    internal void SetReaderContent(SynopsisReaderContent content)
    {
        if (_reader is null) return;
        _reader = content;
        _title = content.Title;
        SendRust();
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
        bool cancelLast = false,
        bool scrollMessageWithDirections = false,
        bool secondaryStaysOpen = false) =>
        ShowModalCore(title, message, primaryLabel, secondaryLabel, destructiveLabel, initialFocus, primaryDismisses,
            secondaryDismisses, cancelLast, scrollMessageWithDirections, secondaryStaysOpen, null, null);

    private void ShowModalCore(string title, string? message, string primaryLabel, string? secondaryLabel,
        string? destructiveLabel, SkylineModalDialogAction initialFocus, bool primaryDismisses, bool secondaryDismisses,
        bool cancelLast, bool scrollMessage, bool secondaryStaysOpen, SynopsisReaderContent? reader, Action? returnFocus)
    {
        Hide();
        _title = title;
        _message = string.IsNullOrWhiteSpace(message) ? null : message;
        _scrollMessage = scrollMessage;
        _primaryDismisses = primaryDismisses;
        _secondaryDismisses = secondaryDismisses;
        _secondaryStaysOpen = secondaryStaysOpen;
        _reader = reader;
        _returnFocus = returnFocus;

        // The buttons in the order shown: Cancel first (last when asked), then the secondary, then the destructive.
        var slots = new List<Slot>(3) { new(SkylineModalDialogAction.Primary, primaryLabel) };
        if (!string.IsNullOrEmpty(secondaryLabel)) slots.Add(new(SkylineModalDialogAction.Secondary, secondaryLabel));
        if (!string.IsNullOrEmpty(destructiveLabel)) slots.Add(new(SkylineModalDialogAction.Destructive, destructiveLabel));
        if (cancelLast)
        {
            slots.RemoveAt(0);
            slots.Add(new(SkylineModalDialogAction.Primary, primaryLabel));
        }
        _slots = [.. slots];
        _focus = Math.Max(0, Array.FindIndex(_slots, slot => slot.Action == initialFocus));

        _backPressed = false;
        _open = true;
        _focusRoot = Window.Current.Content;
        if (_focusRoot is not null) _focusRoot.GettingFocus += OnRootGettingFocus;
        _layer.Visibility = Visibility.Visible;
        IsHitTestVisible = true;
        // Never open Rust before the layer has a size: a collapsed layer has none until its first layout.
        if (_layer.ActualWidth >= 1 && _layer.ActualHeight >= 1) OpenRust();
        else _waitingForSize = true;
    }

    private void OnLayerSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (_waitingForSize && e.NewSize.Width >= 1 && e.NewSize.Height >= 1)
        {
            _waitingForSize = false;
            if (IsOpen) OpenRust();
            return;
        }
        _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
    }

    private void OpenRust()
    {
        CloseRust();
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        _rust = RustDialog.Open(compositor, _container, (float)_layer.ActualWidth, (float)_layer.ActualHeight, PixelScale, OnRustEvent);
        if (_rust is null)
        {
            _container.Dispose();
            _container = null;
            AnswerSafely();
            return;
        }
        RustDialog.Host = _host;
        _host.Title = _title;
        ElementCompositionPreview.SetElementChildVisual(_host, _container);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        SendRust();
        var host = _host;
        FocusRetry.Until(this, () => !IsOpen || !RustShown || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
    }

    /// <summary>ST-6a: the drawing didn't open, so the dialog takes the answer Back gives it, once the caller's
    /// ShowModal has returned; the toast says so. The next opening tries again.</summary>
    private void AnswerSafely()
    {
        var kind = _reader is not null ? DialogKind.Reader : RustQr is not null ? DialogKind.Link : Kind;
        Log.Info($"dialog could not open; answered {DialogSafeAnswer.For(kind)} as Back would");
        Toasts.Show(DialogSafeAnswer.CouldNotOpen);
        var opening = ++_opening;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Normal, () =>
        {
            if (opening == _opening && IsOpen && !RustShown) Dismiss();
        });
    }

    private void CloseRust()
    {
        if (_rust is null && _container is null) return;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_host, null);
        _rust?.Dispose();
        _rust = null;
        if (ReferenceEquals(RustDialog.Host, _host)) RustDialog.Host = null;
        _container?.Dispose();
        _container = null;
        _host.Clear();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    private void SendRust()
    {
        if (_rust is not { } rust || _slots.Length == 0) return;
        var tokens = LayoutV2.Tokens;
        _host.Title = _title;
        rust.Set(RustDialogJson.Modal(_title, _reader is null ? _message : null,
            _slots.Select(slot => (slot.Label, slot.Action == SkylineModalDialogAction.Destructive, true)),
            _focus, RustQr is { } qr ? (qr.Svg, qr.Address, 0) : null,
            (tokens.DialogWidth, tokens.DialogInnerWidth, tokens.DialogButtonWidth(_slots.Length), tokens.ButtonRadius), _reader,
            scrollMessage: _scrollMessage && _reader is null));
    }

    private void OnRustEvent(RustDialog.EventKind kind, int index, string name)
    {
        if (!IsOpen || index < 0 || index >= _slots.Length) return;
        switch (kind)
        {
            case RustDialog.EventKind.Focus:
                _focus = index;
                _host.FocusChanged(index, name);
                break;
            case RustDialog.EventKind.Choose:
                Choose(_slots[index].Action);
                break;
        }
    }

    public void Hide()
    {
        _opening++;
        _waitingForSize = false;
        CloseRust();
        _open = false;
        _reader = null;
        _returnFocus = null;
        _layer.Visibility = Visibility.Collapsed;
        IsHitTestVisible = false;
        _backPressed = false;
        _scrollMessage = false;
        DetachFocusBoundary();
    }

    private void DetachFocusBoundary()
    {
        if (_focusRoot is not null) _focusRoot.GettingFocus -= OnRootGettingFocus;
        _focusRoot = null;
    }

    public bool Dismiss()
    {
        if (!IsOpen) return false;
        // Let the caller move focus while the dialog's host still has it.
        if (Dismissing is { } restoreFocus)
        {
            DetachFocusBoundary();
            restoreFocus();
        }
        else if (_returnFocus is { } returnToOpener)
        {
            DetachFocusBoundary();
            returnToOpener();
        }
        Hide();
        Dismissed?.Invoke();
        return true;
    }

    /// <summary>The dialog's one focus target for the focus router: the host whose keys are Rust's.</summary>
    internal XamlFocusRouter.Binding RouterActions()
    {
        var binding = XamlFocusRouter.Controls("dialog", new Control[] { _host }, named: _host);
        return binding with { Zone = binding.Zone with { EntryRule = Bale.Core.Browse.FocusEntryRule.Named } };
    }

    private static bool IsBackKey(VirtualKey key) => key is VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB;

    private void OnRootGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (IsOpen && !IsWithin(args.NewFocusedElement) && !args.TrySetNewFocusedElement(_host))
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
        else if (SettingsInput.VerticalStep(args.Key) != 0)
        {
            // Up/Down scroll the reader's synopsis and a scrolling message (Rust's); elsewhere they stay put.
            if (_reader is not null || _scrollMessage) return;
            args.Handled = true;
        }
        else if (args.Key == VirtualKey.Tab)
        {
            args.Handled = true;
        }
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs args)
    {
        if (!IsBackKey(args.Key)) return;
        args.Handled = true;
        if (_backPressed) Dismiss();
    }

    private void Choose(SkylineModalDialogAction action)
    {
        if (!IsOpen) return;
        switch (action)
        {
            case SkylineModalDialogAction.Primary when _primaryDismisses:
                Dismiss();
                break;
            case SkylineModalDialogAction.Primary:
                Hide();
                PrimaryClicked?.Invoke();
                break;
            case SkylineModalDialogAction.Secondary when _secondaryStaysOpen:
                SecondaryClicked?.Invoke();
                break;
            case SkylineModalDialogAction.Secondary when _secondaryDismisses:
                Dismiss();
                break;
            case SkylineModalDialogAction.Secondary:
                Hide();
                SecondaryClicked?.Invoke();
                break;
            case SkylineModalDialogAction.Destructive:
                Hide();
                DestructiveClicked?.Invoke();
                Confirmed?.Invoke();
                break;
        }
    }
}
