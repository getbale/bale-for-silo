using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>The profile editor's layout, loading placeholders and D-pad movement (ui-pages.md B.2 item 10).</summary>
public sealed partial class ProfileEditorPage
{
    private static readonly SolidColorBrush DescriptionInk = PillChrome.Brush(LayoutColors.TextSecondary);
    private static readonly SolidColorBrush ErrorInk = PillChrome.Brush(LayoutColors.DestructiveOnDark);

    private readonly ProfilePicture _picture = new(ProfilesLayout.Xbox.EditorPictureSize);
    private PillButton _save = null!;
    private TextBlock _pinValue = null!;
    private TextBlock _kidsValue = null!;
    private TextBlock _ratingValue = null!;
    private TextBlock _librariesValue = null!;
    private Control? _lastInColumn;

    private void BuildLayout()
    {
        var tokens = LayoutV2.Tokens;
        var signIn = SignInLayout.Xbox;
        double small = tokens.GapSmall, large = tokens.GapLarge;
        var template = ButtonTemplateSource.Template;

        TopBar.Attach(this, tagline: "a client for Silo");

        // The scroller reaches past the column on every side, so its clip leaves room for the focus ring.
        var reach = tokens.FocusReach;
        FormScroller.Margin = new Thickness(tokens.ContentLeft - reach, tokens.TopBarBottom, 0, tokens.Platform.Height - tokens.SafeBottom);
        FormScroller.Width = signIn.ColumnWidth + 2 * reach;
        FormScroller.HorizontalAlignment = HorizontalAlignment.Left;
        Form.Padding = new Thickness(reach);

        Title.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(Title, tokens.PageTitle);
        Title.FontWeight = FontWeights.Bold;
        Title.Foreground = LayoutV2.White;
        PillChrome.Field(NameField, NameBox, signIn.ColumnWidth, LucidePaths.User);
        NameField.Margin = LayoutV2.TopGap(large);
        Rows.Margin = LayoutV2.TopGap(small);
        Rows.Spacing = small;
        _pinValue = Row(PinRow, "PIN");
        _kidsValue = Row(KidsRow, "Kids profile", opens: false);
        _ratingValue = Row(RatingRow, "Maximum rating");
        _librariesValue = Row(LibrariesRow, "Libraries");
        FormActions.Margin = LayoutV2.TopGap(large);
        FormActions.Spacing = tokens.GapMedium;
        _save = PillButton.Labelled(SaveButton, template);
        PillButton.Labelled(DeleteButton, template, destructive: true);

        Card.Margin = new Thickness(signIn.CardLeft, (tokens.TopBarBottom + tokens.SafeBottom - signIn.CardHeight) / 2, 0, 0);
        Card.Width = signIn.CardWidth;
        Card.Height = signIn.CardHeight;
        Card.Padding = new Thickness(large, 0, large, 0);
        Card.CornerRadius = new CornerRadius(tokens.PanelRadius);
        Card.Background = PillChrome.Brush(LayoutColors.PanelSurface);
        PictureHost.Child = _picture.Root;
        CardName.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(CardName, tokens.Heading);
        CardName.FontWeight = FontWeights.SemiBold;
        CardName.Margin = LayoutV2.TopGap(tokens.GapMedium);
        PillButton.Labelled(ChangePictureButton, template);
        ChangePictureButton.Margin = LayoutV2.TopGap(large);

        Description.Margin = new Thickness(tokens.ContentLeft, 0, 0, tokens.Platform.Height - tokens.SafeBottom);
        Description.Width = ProfilesLayout.Xbox.DescriptionWidth;
        Description.FontFamily = LayoutV2.Inter;
        Description.FontSize = tokens.Caption.Size;
        Description.LineHeight = tokens.Caption.LineHeight;
        Description.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        Description.TextWrapping = TextWrapping.Wrap;
        Description.TextTrimming = TextTrimming.WordEllipsis;
        Description.MaxLines = LayoutTokens.SettingsDescriptionLines;

        TextBlock Row(Button button, string name, bool opens = true)
        {
            var (label, value) = PillChrome.Row(button, template, opens);
            label.Text = name;
            AutomationProperties.SetName(button, name);
            return value;
        }
    }

    private static void SetValue(Button row, TextBlock value, string text)
    {
        value.Text = text;
        AutomationProperties.SetItemStatus(row, text);
    }

    private void ShowLoadingFields(bool loading)
    {
        EditorLayout.Opacity = loading ? 0 : 1;
        EditorLayout.IsHitTestVisible = !loading;
        FormScroller.IsEnabled = ChangePictureButton.IsEnabled = !loading;
        LoadingTiles.Visibility = loading ? Visibility.Visible : Visibility.Collapsed;
        LayoutUpdated -= DrawLoadingFields;
        LoadingTiles.Children.Clear();
        if (!loading) return;
        LayoutUpdated += DrawLoadingFields;
        DrawLoadingFields(this, null);
    }

    private void DrawLoadingFields(object? sender, object? args)
    {
        if (NameField.ActualWidth <= 0 || LibrariesRow.ActualWidth <= 0 || _picture.Root.ActualWidth <= 0) return;
        LayoutUpdated -= DrawLoadingFields;
        var radius = LayoutV2.Tokens.ButtonRadius;
        foreach (var field in new FrameworkElement[] { NameField, PinRow, KidsRow, RatingRow, LibrariesRow, SaveButton, ChangePictureButton })
            Draw(field, radius);
        Draw(_picture.Root, _picture.Root.ActualWidth / 2);

        void Draw(FrameworkElement element, double corner)
        {
            var origin = element.TransformToVisual(LoadingTiles).TransformPoint(default);
            LoadingSkeleton.Shape(LoadingTiles, origin.X, origin.Y, element.ActualWidth, element.ActualHeight, corner);
        }
    }

    private void OnFormSizeChanged(object sender, SizeChangedEventArgs args) => RevealFocus();

    private void OnFormBringIntoViewRequested(UIElement sender, BringIntoViewRequestedEventArgs args)
    {
        args.Handled = true;
        RevealFocus();
    }

    private void RevealFocus()
    {
        if (_active) FieldKeyboard.RevealFocus(FormScroller, Form.Padding);
    }

    private void OnFormGotFocus(object sender, RoutedEventArgs args)
    {
        if (FocusManager.GetFocusedElement() is not Control focused) return;
#if DEBUG_SERVER
        RedirectRustFocus();
#endif
        _lastFocus = focused;
        if (!ReferenceEquals(focused, ChangePictureButton)) _lastInColumn = focused;
        ShowDescription();
        RevealFocus();
    }

    private void OnGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try { _options.HoldFocus(args); }
        catch (Exception ex) { Log.Error("Profile option focus", ex); }
    }

    /// <summary>The option panel is over the page: the directions stay in it.</summary>
    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
#if DEBUG_SERVER
        if (OnRustChoiceKeyDown(args)) return;
#endif
        if (!_options.IsOpen) return;
        var vertical = SettingsInput.VerticalStep(args.Key);
        if (vertical != 0) _options.Move(vertical);
        args.Handled = vertical != 0 || SettingsInput.HorizontalStep(args.Key) != 0 || args.Key == VirtualKey.Tab;
    }

    /// <summary>The column's focus rows, top to bottom. A wrapped line of buttons is a row of its own.</summary>
    private List<Control[]> FocusRows()
    {
        List<Control[]> rows = [[NameBox], [PinRow], [KidsRow], [RatingRow], [LibrariesRow]];
        for (var line = 0; FormActions.OnLine(line) is { Count: > 0 } items; line++)
            rows.Add(items.OfType<Control>().ToArray());
        return rows;
    }

    /// <summary>Up and Down stay in the column; Left and Right also move between it and "Change picture".</summary>
    private void OnFormPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
#if DEBUG_SERVER
        if (RustFieldKey(args)) return;
#endif
        var current = FocusManager.GetFocusedElement() as Control;
        var field = ReferenceEquals(current, NameBox);
        if (_keyboard.IsVisible)
        {
            if (args.Key != VirtualKey.Enter || !field) return;
            args.Handled = true;
            _keyboard.Hide();
            return;
        }
        if (field && args.Key is VirtualKey.Enter or VirtualKey.GamepadA)
        {
            args.Handled = field;
            if (field && !IsBusy) _keyboard.Show();
            return;
        }
        int vertical = SettingsInput.VerticalStep(args.Key), horizontal = SettingsInput.HorizontalStep(args.Key);
        if (vertical == 0 && horizontal == 0) return;
        args.Handled = true;
        if (current is null) return;
        if (ReferenceEquals(current, ChangePictureButton))
        {
            if (horizontal < 0) Move(_lastInColumn ?? NameBox);
            else if (vertical < 0) BackBar.FocusFrom(current);
            return;
        }
        var rows = FocusRows();
        var index = rows.FindIndex(row => row.Contains(current));
        if (index < 0)
        {
            RestoreFocus();
            return;
        }
        if (horizontal != 0)
        {
            var row = rows[index];
            var next = Array.IndexOf(row, current) + horizontal;
            if (next >= row.Length) Move(ChangePictureButton);
            else if (next >= 0) Move(row[next]);
            return;
        }
        var to = index + vertical;
        if (to < 0) BackBar.FocusFrom(current);
        else if (to < rows.Count) Move(rows[to][0]);

        // Keyboard focus would open the on-screen keyboard for a text field.
        static void Move(Control target) => target.Focus(target is TextBox ? FocusState.Programmatic : FocusState.Keyboard);
    }
}
