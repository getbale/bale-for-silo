using Bale.Core.Layout;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    private Grid? _modalV2;
    private Control? _modalReturnV2;
    private Control? _modalFocusV2;
    private Button[] _choicesV2 = [];
    private int _choiceIndexV2;

    private StackPanel OpenModalV2(Control origin, string title, string hint, double width)
    {
        _modalReturnV2 = origin;
        var layer = new Grid { Background = BrushV2(LayoutColors.Scrim, LayoutTokens.DialogScrimOpacity) };
        var panel = new StackPanel();
        var surface = new Border
        {
            Child = panel,
            Background = BrushV2(LayoutColors.DialogSurface),
            CornerRadius = new CornerRadius(Metrics.DialogRadius),
            Padding = new Thickness(Metrics.DialogPadding),
            Width = width,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var heading = TextV2(title, Metrics.DialogTitle, LayoutColors.TextPrimary);
        heading.FontWeight = FontWeights.Bold;
        panel.Children.Add(heading);
        var instructions = TextV2(hint, Metrics.Caption, LayoutColors.TextTertiary);
        instructions.Margin = new Thickness(0, Metrics.GapSmall, 0, Metrics.GapMedium);
        panel.Children.Add(instructions);
        layer.Children.Add(surface);
        _modalV2 = layer;
        Root.Children.Add(layer);
        return panel;
    }

    private void ShowChoicesV2(Control origin, SettingsPickerModel model, string hint, Action<string> chosen,
        FrameworkElement? sample = null, Action<string>? preview = null)
    {
        if (model.Options.Count == 0) return;
        var panel = OpenModalV2(origin, model.Title, hint, Metrics.SettingsChoicePanelWidth);
        if (sample is not null)
        {
            sample.Margin = new Thickness(0, 0, 0, Metrics.GapMedium);
            panel.Children.Add(sample);
        }

        var list = new StackPanel { Spacing = Metrics.GapSmall, Padding = SettingsViewportInsetsV2 };
        SettingsScroll.OwnBringIntoView(list);
        var scroller = new ScrollViewer
        {
            Content = list,
            IsTabStop = false,
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            MaxHeight = Metrics.DialogInnerMaxHeight + Metrics.GapSmall - Metrics.DialogTitle.LineHeight - Metrics.Caption.LineHeight
                - Metrics.GapSmall - Metrics.GapMedium - (sample is null ? 0 : sample.Height + Metrics.GapMedium),
        };
        panel.Children.Add(VerticalListFadeHost.Wrap(scroller, Metrics.ButtonHeight + Metrics.GapSmall,
            new Thickness(-Metrics.FocusReach, -Metrics.GapSmall, -Metrics.FocusReach, 0)));
        var buttons = new List<Button>(model.Options.Count);
        for (int index = 0; index < model.Options.Count; index++)
        {
            var option = model.Options[index];
            var choiceIndex = index;
            bool selected = option.Id == model.SelectedId;
            var label = TextV2(option.Label, Metrics.Body, LayoutColors.TextPrimary);
            label.VerticalAlignment = VerticalAlignment.Center;
            var check = new FontIcon
            {
                Glyph = "\uE73E",
                FontSize = Metrics.TopBarIconSize,
                Foreground = BrushV2(ProfileAccent.Mark),
                HorizontalAlignment = HorizontalAlignment.Right,
                Visibility = Shown(selected),
            };
            var content = new Grid();
            content.Children.Add(label);
            content.Children.Add(check);
            var (button, surface) = ButtonV2(content);
            button.GotFocus += (_, _) =>
            {
                _choiceIndexV2 = choiceIndex;
                _modalFocusV2 = button;
                surface.Background = BrushV2(LayoutColors.FocusedFill);
                label.Foreground = check.Foreground = BrushV2(LayoutColors.FocusedText);
                label.FontWeight = FontWeights.SemiBold;
                preview?.Invoke(option.Id);
                FocusRetry.Until(this, () => _modalV2 is null || !ReferenceEquals(_modalFocusV2, button)
                    || SettingsScroll.Reveal(scroller, list, button, animate: false));
            };
            button.LostFocus += (_, _) =>
            {
                surface.Background = null;
                label.Foreground = BrushV2(LayoutColors.TextPrimary);
                check.Foreground = BrushV2(ProfileAccent.Mark);
                label.FontWeight = FontWeights.Normal;
            };
            button.Click += (_, _) =>
            {
                CloseModalV2();
                chosen(option.Id);
            };
            buttons.Add(button);
            list.Children.Add(button);
        }
        _choicesV2 = [.. buttons];
        _choiceIndexV2 = model.FocusIndex;
        FocusModalV2(_choicesV2[_choiceIndexV2]);
    }

    private void FocusModalV2(Control target)
    {
        _modalFocusV2 = target;
        var layer = _modalV2;
        FocusRetry.Until(this, () => !ReferenceEquals(_modalV2, layer) || !ReferenceEquals(_modalFocusV2, target)
            || (target.Focus(FocusState.Programmatic) && target.FocusState != FocusState.Unfocused));
    }

    private void MoveChoiceV2(int step)
    {
        if (_choicesV2.Length == 0) return;
        var index = Math.Clamp(_choiceIndexV2 + step, 0, _choicesV2.Length - 1);
        FocusModalV2(_choicesV2[index]);
    }

    private bool CloseModalV2(bool restore = true)
    {
        if (_modalV2 is not { } layer) return false;
        _modalV2 = null;
        _modalFocusV2 = null;
        _choicesV2 = [];
        var origin = _modalReturnV2;
        _modalReturnV2 = null;
        // Moving focus while both targets are attached avoids XAML's automatic move to Account.
        if (restore && origin is not null) FocusTarget(origin);
        Root.Children.Remove(layer);
        return true;
    }
}
