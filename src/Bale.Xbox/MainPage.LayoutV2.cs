using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>The sign-in pages' layout and D-pad movement (ui-pages.md B.2 item 9, behavior-spec.md §3).</summary>
public sealed partial class MainPage
{
    // Lucide "info"; not among the icons docs/ui vendors yet.
    private const string InfoIcon = "M 2 12 A 10 10 0 0 1 22 12 A 10 10 0 0 1 2 12 Z M 12 16 v -4 M 12 8 h .01";
    private static readonly SolidColorBrush Secondary = PillChrome.Brush(LayoutColors.TextSecondary);
    private static readonly SolidColorBrush Tertiary = PillChrome.Brush(LayoutColors.TextTertiary);
    private static readonly SolidColorBrush Quaternary = PillChrome.Brush(LayoutColors.TextQuaternary);
    private static readonly SolidColorBrush Destructive = PillChrome.Brush(LayoutColors.DestructiveOnDark);

    private PillButton _connect = null!;
    private PillButton _newCode = null!;
    private PillButton _signIn = null!;
    private PillButton _reveal = null!;
    private TextBlock[] _nearbyNames = [];
    private TextBlock[] _nearbyAddresses = [];
    private readonly Dictionary<Control, Control> _rowMemory = [];

    private bool PasswordOpen => CodePanel.Visibility == Visibility.Visible && PasswordPanel.Visibility == Visibility.Visible;

    private void BuildLayout()
    {
        var tokens = LayoutV2.Tokens;
        var layout = SignInLayout.Xbox;
        double small = tokens.GapSmall, medium = tokens.GapMedium, large = tokens.GapLarge;

        TopBar.Attach(this, tagline: "a client for Silo");

        // The scroller reaches past the column on every side, so its clip leaves room for the focus ring.
        var reach = tokens.FocusReach;
        var column = new Thickness(tokens.ContentLeft - reach, tokens.TopBarBottom, 0, tokens.Platform.Height - tokens.SafeBottom);
        foreach (var panel in new[] { ServerPanel, CodePanel })
        {
            panel.Margin = column;
            panel.Width = layout.ColumnWidth + 2 * reach;
            panel.HorizontalAlignment = HorizontalAlignment.Left;
        }
        ServerCopy.Padding = CodeCopy.Padding = new Thickness(reach);

        Card.Margin = new Thickness(layout.CardLeft, (tokens.TopBarBottom + tokens.SafeBottom - layout.CardHeight) / 2, 0, 0);
        Card.Width = layout.CardWidth;
        Card.Height = layout.CardHeight;
        Card.Padding = new Thickness(large);
        Card.CornerRadius = new CornerRadius(tokens.PanelRadius);
        Card.Background = PillChrome.Brush(LayoutColors.PanelSurface);

        // Server address
        Line(ServerTitle, tokens.PageTitle, LayoutV2.White, 0, FontWeights.Bold);
        Line(ServerLead, tokens.Body, Secondary, small);
        PillChrome.Field(ServerField, ServerBox, layout.ColumnWidth);
        ServerField.Margin = LayoutV2.TopGap(large);
        Line(ServerError, tokens.Body, Destructive, small);
        Line(ServerSecurityHint, tokens.Body, Quaternary, small);
        ButtonRow(ServerActions, large);
        _connect = PillButton.Labelled(ConnectButton, ButtonTemplateSource.Template);
        PillButton.Labelled(AdvancedButton, ButtonTemplateSource.Template);
        AdvancedPanel.Margin = LayoutV2.TopGap(medium);
        AdvancedPanel.Spacing = small;
        SchemeActions.Spacing = small;
        foreach (var scheme in new[] { AutoButton, HttpsButton, HttpButton })
            LayoutV2Pill.Attach(scheme, PillTemplateSource.Template);
        PillChrome.Field(PortField, PortBox, layout.PortWidth);
        NearbyPanel.Margin = LayoutV2.TopGap(large);
        NearbyPanel.Spacing = small;
        Line(NearbyTitle, tokens.Caption, Tertiary, 0);
        NearbyTitle.CharacterSpacing = 80; // .08 em
        var first = PillChrome.Row(NearbyFirst, ButtonTemplateSource.Template);
        var second = PillChrome.Row(NearbySecond, ButtonTemplateSource.Template);
        _nearbyNames = [first.Name, second.Name];
        _nearbyAddresses = [first.Value, second.Value];

        PhoneIcon.Child = LucideIcon.Create(LucidePaths.Smartphone, layout.CardIconSize);
        Line(PhoneTitle, tokens.Heading, LayoutV2.White, medium, FontWeights.SemiBold, centred: true);
        Line(PhoneText, tokens.Body, Tertiary, small, centred: true);

        // Sign in
        Notices.Spacing = small;
        Notice(SessionNotice, SessionNoticeIcon, SessionNoticeText);
        Notice(SecurityNotice, SecurityNoticeIcon, SecurityNoticeText);
        NotEncryptedText.Foreground = Destructive;
        Line(SignInTitle, tokens.PageTitle, LayoutV2.White, 0, FontWeights.Bold);
        Line(SignInInstructions, tokens.Body, Secondary, small);
        Line(PhoneHint, tokens.Body, Quaternary, small);
        PasswordPanel.Margin = LayoutV2.TopGap(large);
        PillChrome.Field(UsernameField, UsernameBox, layout.ColumnWidth, LucidePaths.User);
        PasswordRow.Margin = LayoutV2.TopGap(small);
        PasswordRow.Spacing = small;
        PillChrome.Field(PasswordField, PasswordInput, layout.PasswordWidth, LucidePaths.Lock);
        _reveal = PillButton.Round(RevealButton, ButtonTemplateSource.Template, LucidePaths.Eye);
        Line(PasswordError, tokens.Body, Destructive, small);
        Line(ProviderHint, tokens.Body, Quaternary, small);
        ButtonRow(SignInActions, large);
        _newCode = PillButton.Labelled(NewCodeButton, ButtonTemplateSource.Template);
        PillButton.Labelled(PasswordButton, ButtonTemplateSource.Template);
        _signIn = PillButton.Labelled(SignInButton, ButtonTemplateSource.Template);
        PillButton.Labelled(ChangeServerButton, ButtonTemplateSource.Template);

        // Code card
        QrFrame.Padding = new Thickness(layout.QrPadding);
        QrFrame.CornerRadius = new CornerRadius(layout.QrRadius);
        QrImage.Width = QrImage.Height = layout.QrSize;
        Line(QrFallback, tokens.Body, PillChrome.Brush(LayoutColors.FocusedText), 0, centred: true);
        QrFallback.VerticalAlignment = VerticalAlignment.Center;
        CodeBox.Margin = LayoutV2.TopGap(medium);
        Line(CodeText, tokens.PageTitle, LayoutV2.White, 0, FontWeights.Bold);
        CodeText.TextWrapping = TextWrapping.NoWrap;
        CodeText.CharacterSpacing = (int)Math.Round(1000 * layout.CodeTracking / tokens.PageTitle.Size);
        Line(ActivateText, tokens.Body, Tertiary, tokens.Unit, centred: true);
        PairingRow.Margin = LayoutV2.TopGap(medium);
        PairingRow.ColumnSpacing = small;
        Line(PairingStatus, tokens.Body, Quaternary, 0, centred: true);

        UsernameBox.TextChanged += (_, _) => UpdateReady();
        PasswordInput.PasswordChanged += (_, _) => UpdateReady();
        ServerBox.TextChanged += (_, _) => UpdateReady();
        UpdateReady();

        static void Line(TextBlock text, LayoutText type, Brush ink, double top, FontWeight? weight = null, bool centred = false)
        {
            text.FontFamily = LayoutV2.Inter;
            text.FontSize = type.Size;
            text.LineHeight = type.LineHeight;
            text.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
            text.TextWrapping = TextWrapping.WrapWholeWords;
            text.FontWeight = weight ?? FontWeights.Normal;
            text.Foreground = ink;
            text.Margin = LayoutV2.TopGap(top);
            text.HorizontalAlignment = centred ? HorizontalAlignment.Center : HorizontalAlignment.Left;
            text.TextAlignment = centred ? TextAlignment.Center : TextAlignment.Left;
        }

        void ButtonRow(FlowRow row, double top)
        {
            row.Margin = LayoutV2.TopGap(top);
            row.Spacing = medium;
        }

        void Notice(Grid row, Border icon, TextBlock text)
        {
            row.ColumnSpacing = small;
            icon.Height = tokens.Body.LineHeight;
            icon.Child = LucideIcon.Create(InfoIcon, layout.IconSize, ink: PillChrome.Ink(LayoutColors.TextSecondary));
            Line(text, tokens.Body, Secondary, 0);
        }
    }

    /// <summary>Narrows wrapped lines until they are about equal, without adding one (the design's balanced wrapping).</summary>
    private static void Balance(TextBlock text, double width)
    {
        text.MaxWidth = width;
        if (text.Visibility != Visibility.Visible) return;
        double Height(double at)
        {
            text.Measure(new Size(at, double.PositiveInfinity));
            return text.DesiredSize.Height;
        }
        var height = Height(width);
        double low = width / 2, high = width;
        if (height <= text.LineHeight + text.Margin.Top + 1) return; // One line.
        while (high - low > 1)
        {
            var middle = (low + high) / 2;
            if (Height(middle) <= height) high = middle;
            else low = middle;
        }
        text.MaxWidth = Math.Ceiling(high);
    }

    /// <summary>Dims the buttons that can't act yet.</summary>
    private void UpdateReady()
    {
        _connect.Ready = !_connecting && !string.IsNullOrWhiteSpace(ServerBox.Text);
        _signIn.Ready = _options.PasswordAvailable && Bale.Core.Auth.AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy);
        _newCode.Ready = !_passwordBusy;
    }

    /// <summary>The Back button shows only where Back stays inside the app.</summary>
    private void UpdateBack()
    {
        var inside = PasswordOpen && !_passwordOnly
            || (_fromAccounts || ServerPanel.Visibility == Visibility.Visible) && Frame?.CanGoBack == true;
#if DEBUG_SERVER
        inside |= IsAuthPreview;
#endif
        TopBar.ShowBack = inside;
    }

    /// <summary>The visible page's focus rows, top to bottom.</summary>
    private List<Control[]> FocusRows()
    {
        List<Control[]> rows = [];
        void Add(params Control[] row)
        {
            var controls = row.Where(XamlFocusRouter.IsFocusable).ToArray();
            if (controls.Length > 0) rows.Add(controls);
        }
        void AddFlow(FlowRow flow)
        {
            // A wrapped line is a row of its own.
            for (var line = 0; flow.OnLine(line) is { Count: > 0 } items; line++)
                Add(items.OfType<Control>().ToArray());
        }

        if (ServerPanel.Visibility == Visibility.Visible)
        {
            Add(ServerBox);
            AddFlow(ServerActions);
            if (AdvancedPanel.Visibility == Visibility.Visible)
            {
                AddFlow(SchemeActions);
                Add(PortBox);
            }
            if (NearbyPanel.Visibility == Visibility.Visible)
            {
                Add(NearbyFirst);
                Add(NearbySecond);
            }
        }
        else
        {
            if (PasswordOpen)
            {
                Add(UsernameBox);
                Add(PasswordInput, RevealButton);
            }
            AddFlow(SignInActions);
        }
        return rows;
    }

    /// <summary>FR-4: where a move up or down lands in a row: its main control, else the one last focused there.</summary>
    private Control Entry(Control[] row)
    {
        if (row.Contains(PasswordInput)) return PasswordInput;
        if (row.Contains(SignInButton)) return SignInButton;
        if (row.Contains(AutoButton)) return new[] { AutoButton, HttpsButton, HttpButton }.First(scheme => scheme.IsChecked == true);
        return _rowMemory.TryGetValue(row[0], out var last) && row.Contains(last) ? last : row[0];
    }

    /// <summary>Up and Down move between rows, Left and Right inside one; nothing else moves focus on these pages.</summary>
    private void OnAuthPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        var current = FocusManager.GetFocusedElement() as Control;
        var field = current is TextBox or PasswordBox;
        if (_keyboardVisible)
        {
            if (args.Key != VirtualKey.Enter || !field) return;
            args.Handled = true;
            if (ReferenceEquals(current, UsernameBox))
            {
                HideKeyboard();
                PasswordInput.Focus(FocusState.Programmatic);
            }
            else if (ReferenceEquals(current, PasswordInput))
            {
                if (Bale.Core.Auth.AuthInputRules.CanSubmit(UsernameBox.Text, PasswordInput.Password, _passwordBusy)) OnSignInClick(sender, args);
            }
            else OnConnectClick(sender, args);
            return;
        }
        if (field && args.Key is VirtualKey.Enter or VirtualKey.GamepadA)
        {
            args.Handled = field;
            if (field && !_connecting && !_passwordBusy) _inputPane?.TryShow();
            return;
        }
        int vertical = SettingsInput.VerticalStep(args.Key), horizontal = SettingsInput.HorizontalStep(args.Key);
        if (vertical == 0 && horizontal == 0) return;
        args.Handled = true;
        var rows = FocusRows();
        var index = rows.FindIndex(row => row.Contains(current));
        if (index < 0 || current is null)
        {
            RestoreFocus();
            return;
        }
        var from = rows[index];
        if (horizontal != 0)
        {
            var next = Array.IndexOf(from, current) + horizontal;
            if (next >= 0 && next < from.Length) Move(from[next]);
            return;
        }
        _rowMemory[from[0]] = current;
        var to = index + vertical;
        if (to < 0) BackBar.FocusFrom(current);
        else if (to < rows.Count) Move(Entry(rows[to]));

        // Keyboard focus would open the on-screen keyboard for a text field.
        static void Move(Control target) =>
            target.Focus(target is TextBox or PasswordBox ? FocusState.Programmatic : FocusState.Keyboard);
    }

    private void OnPanelFocus(object sender, RoutedEventArgs args) => RevealFocus();
    private void OnPanelSizeChanged(object sender, SizeChangedEventArgs args) => RevealFocus();

    private void OnPanelBringIntoViewRequested(UIElement sender, BringIntoViewRequestedEventArgs args)
    {
        args.Handled = true;
        RevealFocus();
    }

    /// <summary>Copy taller than its space (the on-screen keyboard is up) scrolls to the focused control, never sideways.</summary>
    private void RevealFocus()
    {
        var (panel, copy) = ServerPanel.Visibility == Visibility.Visible ? (ServerPanel, ServerCopy) : (CodePanel, CodeCopy);
        if (!_active || HttpPrompt.IsOpen || panel.ViewportHeight <= 0
            || FocusManager.GetFocusedElement() is not FrameworkElement control || control.ActualHeight <= 0
            || !SettingsInput.IsWithin(control, panel)) return;
        var bounds = control.TransformToVisual(panel).TransformBounds(new Rect(0, 0, control.ActualWidth, control.ActualHeight));
        var top = bounds.Top - copy.Padding.Top;
        var bottom = bounds.Bottom + copy.Padding.Bottom;
        var distance = top < 0 ? top : Math.Max(0, bottom - panel.ViewportHeight);
        var offset = Math.Clamp(panel.VerticalOffset + distance, 0, panel.ScrollableHeight);
        if (Math.Abs(offset - panel.VerticalOffset) > 0.5)
            panel.ChangeView(null, offset, null, disableAnimation: true);
    }
}
