using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>
/// The option panel over a page: Settings' choices and the profile editor's. It is a layer in the page's root, which
/// passes it the direction keys (<see cref="Move"/>), Back (<see cref="Close"/>) and focus changes (<see cref="HoldFocus"/>).
/// </summary>
/// <param name="focusOrigin">Focuses the control the panel was opened from.</param>
internal sealed class OptionPanel(Grid root, ControlTemplate template, Action<Control> focusOrigin)
{
    private Grid? _layer;
    private Control? _origin;
    private Control? _focus;
    private Button[] _choices = [];
    private int _index;

    internal bool IsOpen => _layer is not null;

    /// <summary>An empty panel under its title and hint.</summary>
    internal StackPanel Open(Control origin, string title, string hint, double width)
    {
        var tokens = LayoutV2.Tokens;
        _origin = origin;
        var layer = new Grid { Background = PillChrome.Brush(LayoutColors.Scrim, LayoutTokens.DialogScrimOpacity) };
        var panel = new StackPanel();
        var surface = new Border
        {
            Child = panel,
            Background = PillChrome.Brush(LayoutColors.DialogSurface),
            CornerRadius = new CornerRadius(tokens.DialogRadius),
            Padding = new Thickness(tokens.DialogPadding),
            Width = width,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var heading = Text(title, tokens.DialogTitle, LayoutColors.TextPrimary);
        heading.FontWeight = FontWeights.Bold;
        panel.Children.Add(heading);
        var instructions = Text(hint, tokens.Caption, LayoutColors.TextTertiary);
        instructions.Margin = new Thickness(0, tokens.GapSmall, 0, tokens.GapMedium);
        panel.Children.Add(instructions);
        layer.Children.Add(surface);
        _layer = layer;
        root.Children.Add(layer);
        return panel;
    }

    /// <summary>One choice: it opens on the current one, and choosing closes it.</summary>
    internal void ShowChoices(Control origin, SettingsPickerModel model, string hint, Action<string> chosen,
        FrameworkElement? sample = null, Action<string>? preview = null) =>
        Show(origin, model, hint, id => id == model.SelectedId, id =>
        {
            Close();
            chosen(id);
        }, sample, preview);

    /// <summary>Any number of choices: each toggles in place and the panel stays open until Back.</summary>
    internal void ShowChecks(Control origin, SettingsPickerModel model, string hint, Func<string, bool> isChecked, Action<string> toggle) =>
        Show(origin, model, hint, isChecked, toggle, null, null);

    private void Show(Control origin, SettingsPickerModel model, string hint, Func<string, bool> isChecked, Action<string> select,
        FrameworkElement? sample, Action<string>? preview)
    {
        if (model.Options.Count == 0) return;
        var tokens = LayoutV2.Tokens;
        var panel = Open(origin, model.Title, hint, tokens.SettingsChoicePanelWidth);
        if (sample is not null)
        {
            sample.Margin = new Thickness(0, 0, 0, tokens.GapMedium);
            panel.Children.Add(sample);
        }

        var list = new StackPanel
        {
            Spacing = tokens.GapSmall,
            Padding = new Thickness(tokens.FocusReach, tokens.GapSmall, tokens.FocusReach, tokens.GapSmall),
        };
        SettingsScroll.OwnBringIntoView(list);
        var scroller = new ScrollViewer
        {
            Content = list,
            IsTabStop = false,
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            MaxHeight = tokens.DialogInnerMaxHeight + tokens.GapSmall - tokens.DialogTitle.LineHeight - tokens.Caption.LineHeight
                - tokens.GapSmall - tokens.GapMedium - (sample is null ? 0 : sample.Height + tokens.GapMedium),
        };
        panel.Children.Add(VerticalListFadeHost.Wrap(scroller, tokens.ButtonHeight + tokens.GapSmall,
            new Thickness(-tokens.FocusReach, -tokens.GapSmall, -tokens.FocusReach, 0)));
        var buttons = new List<Button>(model.Options.Count);
        var checks = new List<(string Id, FontIcon Check)>(model.Options.Count);
        for (int index = 0; index < model.Options.Count; index++)
        {
            var option = model.Options[index];
            var choiceIndex = index;
            var label = Text(option.Label, tokens.Body, LayoutColors.TextPrimary);
            label.VerticalAlignment = VerticalAlignment.Center;
            label.TextTrimming = TextTrimming.CharacterEllipsis;
            var check = new FontIcon
            {
                Glyph = "",
                FontSize = tokens.TopBarIconSize,
                Foreground = PillChrome.Brush(ProfileAccent.Mark),
                HorizontalAlignment = HorizontalAlignment.Right,
                Visibility = Shown(isChecked(option.Id)),
            };
            var content = new Grid { ColumnSpacing = tokens.GapSmall };
            content.ColumnDefinitions.Add(new ColumnDefinition());
            content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Grid.SetColumn(check, 1);
            content.Children.Add(label);
            content.Children.Add(check);
            var button = new Button { Height = tokens.ButtonHeight, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
            var surface = LayoutV2.Button(button, template, content, tokens.ButtonRadius, null,
                new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0));
            Windows.UI.Xaml.Automation.AutomationProperties.SetName(button, option.Label);
            button.GotFocus += (_, _) =>
            {
                _index = choiceIndex;
                _focus = button;
                surface.Background = PillChrome.Brush(LayoutColors.FocusedFill);
                label.Foreground = check.Foreground = PillChrome.Brush(LayoutColors.FocusedText);
                label.FontWeight = FontWeights.SemiBold;
                preview?.Invoke(option.Id);
                FocusRetry.Until(root, () => !IsOpen || !ReferenceEquals(_focus, button)
                    || SettingsScroll.Reveal(scroller, list, button, animate: false));
            };
            button.LostFocus += (_, _) =>
            {
                surface.Background = null;
                label.Foreground = PillChrome.Brush(LayoutColors.TextPrimary);
                check.Foreground = PillChrome.Brush(ProfileAccent.Mark);
                label.FontWeight = FontWeights.Normal;
            };
            button.Click += (_, _) =>
            {
                select(option.Id);
                foreach (var (id, mark) in checks) mark.Visibility = Shown(isChecked(id));
            };
            buttons.Add(button);
            checks.Add((option.Id, check));
            list.Children.Add(button);
        }
        _choices = [.. buttons];
        _index = model.FocusIndex;
        Focus(_choices[_index]);
    }

    internal void Focus(Control target)
    {
        _focus = target;
        var layer = _layer;
        FocusRetry.Until(root, () => !ReferenceEquals(_layer, layer) || !ReferenceEquals(_focus, target)
            || (target.Focus(FocusState.Programmatic) && target.FocusState != FocusState.Unfocused));
    }

    /// <summary>The page's own content in the panel took focus.</summary>
    internal void Focused(Control target) => _focus = target;

    internal void Move(int step)
    {
        if (_choices.Length == 0) return;
        var index = Math.Clamp(_index + step, 0, _choices.Length - 1);
        Focus(_choices[index]);
    }

    /// <summary>No focus leaves the open panel: it goes back to the panel's current option.</summary>
    internal void HoldFocus(GettingFocusEventArgs args)
    {
        if (_layer is not { } layer || SettingsInput.IsWithin(args.NewFocusedElement, layer)) return;
        if (_focus is not { } choice || !args.TrySetNewFocusedElement(choice)) args.Cancel = true;
    }

    internal bool Close(bool restore = true)
    {
        if (_layer is not { } layer) return false;
        _layer = null;
        _focus = null;
        _choices = [];
        var origin = _origin;
        _origin = null;
        // Moving focus while both targets are attached avoids XAML's automatic move to another control.
        if (restore && origin is not null) focusOrigin(origin);
        root.Children.Remove(layer);
        return true;
    }

    private static Visibility Shown(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;

    private static TextBlock Text(string text, LayoutText font, uint color) => new()
    {
        Text = text,
        FontFamily = LayoutV2.Inter,
        FontSize = font.Size,
        LineHeight = font.LineHeight,
        LineStackingStrategy = LineStackingStrategy.BlockLineHeight,
        Foreground = PillChrome.Brush(color),
    };
}
