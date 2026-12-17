using Bale.Core.Auth;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Controls;

/// <summary>The PIN pad (ui-pages.md B.2 item 10). Verification belongs to the caller; this never selects or persists a profile.</summary>
public sealed partial class ProfilePinDialog : UserControl
{
    private static readonly SolidColorBrush RestFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.PillFillOpacity);
    private static readonly SolidColorBrush FocusedInk = PillChrome.Brush(LayoutColors.FocusedText);
    private static readonly SolidColorBrush StatusInk = PillChrome.Brush(LayoutColors.TextTertiary);
    private static readonly SolidColorBrush ErrorInk = PillChrome.Brush(LayoutColors.DestructiveOnDark);
    private static readonly SolidColorBrush EmptyDot = PillChrome.Brush(LayoutColors.FillOnDark, 0.40);
    private readonly ProfilePin _pin = new();
    private readonly ProfilePicture _picture = new(ProfilesLayout.Xbox.PinPictureSize);
    private Button _five = null!;
    private UIElement? _focusRoot;
    private Control? _opener;
    private string _prompt = "Enter your PIN";
    private bool _verifying;
    private bool _error;
    public bool IsOpen => PinPanel.Visibility == Visibility.Visible;
    public event Action<string>? PinEntered;
    public event Action? Dismissed;

    public ProfilePinDialog()
    {
        InitializeComponent();
        Build();
        Unloaded += (_, _) => Hide(restoreFocus: false);
    }

    private void Build()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        PinPanel.Background = PillChrome.Brush(LayoutColors.Scrim, LayoutColors.DialogScrimOpacity);
        Card.Width = layout.PinPanelWidth;
        Surface.Background = PillChrome.Brush(LayoutColors.DialogSurface);
        Surface.CornerRadius = new CornerRadius(tokens.PanelRadius);
        ShadowMask.RadiusX = ShadowMask.RadiusY = tokens.PanelRadius;
        Contents.Padding = new Thickness(tokens.GapLarge);

        PictureHost.Child = _picture.Root;
        LayoutV2.TextLine(PinName, tokens.Heading);
        PinName.FontFamily = PinStatus.FontFamily = LayoutV2.Inter;
        PinName.FontWeight = FontWeights.SemiBold;
        PinName.Foreground = LayoutV2.White;
        PinName.Margin = LayoutV2.TopGap(tokens.GapSmall);
        PinStatus.FontSize = tokens.Body.Size;
        PinStatus.LineHeight = tokens.Body.LineHeight;
        PinStatus.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        PinStatus.TextWrapping = TextWrapping.WrapWholeWords;
        PinStatus.Margin = LayoutV2.TopGap(tokens.Unit);

        PinDots.Spacing = layout.PinDotGap;
        PinDots.Margin = new Thickness(0, tokens.GapMedium, 0, tokens.GapLarge);
        for (var index = 0; index < 4; index++)
            PinDots.Children.Add(new Ellipse { Width = layout.PinDotSize, Height = layout.PinDotSize, StrokeThickness = layout.PinDotStroke });

        PinKeypad.ColumnSpacing = PinKeypad.RowSpacing = layout.PinKeyGap;
        for (var column = 0; column < 3; column++)
            PinKeypad.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(tokens.ButtonHeight) });
        for (var row = 0; row < 4; row++)
            PinKeypad.RowDefinitions.Add(new RowDefinition { Height = new GridLength(tokens.ButtonHeight) });
        for (var digit = 1; digit <= 9; digit++)
        {
            var key = Key(digit.ToString(System.Globalization.CultureInfo.InvariantCulture), (digit - 1) / 3, (digit - 1) % 3);
            if (digit == 5) _five = key;
        }
        Key("0", 3, 1);
        AutomationProperties.SetName(Key("⌫", 3, 2), "Backspace");
    }

    private Button Key(string text, int row, int column)
    {
        var tokens = LayoutV2.Tokens;
        var label = new TextBlock { Text = text, HorizontalAlignment = HorizontalAlignment.Center, FontWeight = FontWeights.Medium, Foreground = LayoutV2.White };
        LayoutV2.CenterButtonLabel(label);
        label.FontSize = tokens.Heading.Size;
        var button = new Button { Width = tokens.ButtonHeight, Height = tokens.ButtonHeight, FontFamily = LayoutV2.Inter };
        var surface = LayoutV2.Button(button, ButtonTemplateSource.Template, label, tokens.ButtonHeight / 2, RestFill, new Thickness(0));
        AutomationProperties.SetName(button, text);
        button.GotFocus += (_, _) => Paint(true);
        button.LostFocus += (_, _) => Paint(false);
        button.Click += (_, _) =>
        {
            if (text.Length == 1 && char.IsAsciiDigit(text[0])) EnterDigit(text[0]);
            else DeleteDigit();
        };
        Grid.SetRow(button, row);
        Grid.SetColumn(button, column);
        PinKeypad.Children.Add(button);
        return button;

        void Paint(bool focused)
        {
            surface.Background = focused ? LayoutV2.White : RestFill;
            label.Foreground = focused ? FocusedInk : LayoutV2.White;
        }
    }

    public void Show(ProfileView profile, string prompt = "Enter your PIN")
    {
        Hide(restoreFocus: false);
        _opener = FocusManager.GetFocusedElement() as Control;
        _prompt = prompt;
        _pin.Clear();
        _error = _verifying = false;
        PinName.Text = profile.Name;
        PinName.Visibility = string.IsNullOrEmpty(profile.Name) ? Visibility.Collapsed : Visibility.Visible;
        _picture.Show(profile);
        ClearError();
        PaintDots();
        _focusRoot = Window.Current.Content;
        if (_focusRoot is not null) _focusRoot.GettingFocus += OnGettingFocus;
        PinPanel.Visibility = Visibility.Visible;
        SurfaceShadow.Attach(ShadowHost, ShadowMask, LayoutV2.FloatingSurfaceShadow);
        IsHitTestVisible = true;
#if DEBUG_SERVER
        if (OpenRust(profile)) return;
#endif
        FocusRetry.Until(this, () => !IsOpen || _five.Focus(FocusState.Programmatic));
    }

    public void Hide(bool restoreFocus = true)
    {
        var wasOpen = IsOpen;
#if DEBUG_SERVER
        CloseRust();
#endif
        PinPanel.Visibility = Visibility.Collapsed;
        UiShadow.Detach(ShadowHost);
        IsHitTestVisible = false;
        _pin.Clear();
        _verifying = false;
        if (_focusRoot is not null) _focusRoot.GettingFocus -= OnGettingFocus;
        _focusRoot = null;
        var opener = _opener;
        _opener = null;
        if (wasOpen && restoreFocus && opener is not null)
            FocusRetry.Until(opener, () => IsOpen || opener.Focus(FocusState.Programmatic));
    }

    public bool Dismiss()
    {
        if (!IsOpen) return false;
        Hide();
        Dismissed?.Invoke();
        return true;
    }

    public void SetVerifying(bool value)
    {
        _verifying = value;
        if (value) PinStatus.Text = "Checking…";
        else if (!_error) ClearError();
#if DEBUG_SERVER
        SendRust();
#endif
    }

    public void ShowError(string message)
    {
        _pin.Clear();
        _verifying = false;
        _error = true;
        PinStatus.Text = message;
        PinStatus.Foreground = ErrorInk;
        PaintDots();
#if DEBUG_SERVER
        SendRust();
#endif
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (!IsOpen || SettingsInput.IsWithin(args.NewFocusedElement, this)) return;
            Control fallback = _five;
#if DEBUG_SERVER
            if (RustShown && _rustHost is { } host) fallback = host;
#endif
            if (!args.TrySetNewFocusedElement(fallback)) args.Cancel = true;
        }
        catch (Exception ex) { Log.Error("Profile PIN focus", ex); }
    }

    private void OnPinPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (args.Key == VirtualKey.Back)
        {
            // App.OnBackKey treats Backspace as Back outside text boxes. On the keypad it deletes a dot.
            args.Handled = true;
            DeleteDigit();
            return;
        }
        var key = (int)args.Key;
        if (key >= (int)VirtualKey.Number0 && key <= (int)VirtualKey.Number9)
        {
            args.Handled = true;
            EnterDigit((char)('0' + key - (int)VirtualKey.Number0));
            return;
        }
        if (key >= (int)VirtualKey.NumberPad0 && key <= (int)VirtualKey.NumberPad9)
        {
            args.Handled = true;
            EnterDigit((char)('0' + key - (int)VirtualKey.NumberPad0));
            return;
        }
#if DEBUG_SERVER
        // The Rust keypad moves its own focus.
        if (RustShown) return;
#endif
        var x = SettingsInput.HorizontalStep(args.Key);
        var y = SettingsInput.VerticalStep(args.Key);
        if (x == 0 && y == 0) return;
        args.Handled = true;
        if (FocusManager.GetFocusedElement() is not Button focused) return;
        if (!PinKeypad.Children.Contains(focused)) return;
        var row = Grid.GetRow(focused);
        var column = Grid.GetColumn(focused);
        var target = PinKeypad.Children.OfType<Button>().FirstOrDefault(button =>
            Grid.GetRow(button) == row + y && Grid.GetColumn(button) == column + x);
        target?.Focus(FocusState.Keyboard);
        // Empty cells and every keypad edge stay put, never move diagonally.
    }

    private void EnterDigit(char digit)
    {
        if (_verifying || !IsOpen || !_pin.Append(digit)) return;
        ClearError();
        PaintDots();
        if (_pin.IsComplete)
        {
            SetVerifying(true);
            PinEntered?.Invoke(_pin.Digits);
        }
    }

    private void DeleteDigit()
    {
        if (_verifying) return;
        _pin.Delete();
        ClearError();
        PaintDots();
    }

    private void ClearError()
    {
        _error = false;
        PinStatus.Text = _prompt;
        PinStatus.Foreground = StatusInk;
#if DEBUG_SERVER
        SendRust();
#endif
    }

    private void PaintDots()
    {
        var index = 0;
        foreach (var dot in PinDots.Children.OfType<Ellipse>())
        {
            var filled = index++ < _pin.Digits.Length;
            dot.Fill = filled ? LayoutV2.White : null;
            dot.Stroke = filled ? null : EmptyDot;
        }
#if DEBUG_SERVER
        SendRust();
#endif
    }
}
