using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Controls;
using Windows.System;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    private enum CategoryV2 { Account, Playback, Audio, Subtitles, Appearance, About }
    private enum RowKindV2 { Panel, Toggle, Info, Action, Destructive }

    private sealed record RowV2(Button Button, Border Surface, TextBlock Label, TextBlock Value,
        TextBlock? Chevron, string Description, Func<string?>? LockReason, RowKindV2 Kind);

    private static readonly LayoutTokens Metrics = LayoutV2.Tokens;
    private readonly Dictionary<CategoryV2, (Button Button, Border Surface, TextBlock Label)> _categoriesV2 = [];
    private readonly Dictionary<CategoryV2, StackPanel> _panesV2 = [];
    private readonly Dictionary<CategoryV2, Button> _rememberedV2 = [];
    private readonly Dictionary<Control, RowV2> _rowsV2 = [];
    // A row's choice as its Click runs it, and the group headers: for the Rust page (SettingsPage.RustV2.cs).
    private readonly Dictionary<Button, Action> _selectV2 = [];
    private readonly HashSet<TextBlock> _headersV2 = [];
    private Grid? _contentV2;
    private ScrollViewer? _scrollV2;
    private TextBlock? _descriptionV2;
    private CategoryV2 _categoryV2;
    private OptionPanel? _panelV2;

    private OptionPanel PanelV2 => _panelV2 ??= new(Root, V2ButtonTemplateSource.Template, FocusTarget);

    private void BuildFrameV2()
    {
        var frame = new Grid
        {
            Margin = new Thickness(Metrics.ContentLeft, Metrics.SearchHeaderTop,
                Metrics.Platform.Width - Metrics.ContentRight, Metrics.Platform.Height - Metrics.SafeBottom),
        };
        Root.Children.Insert(0, frame);
        frame.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Metrics.PageTitle.LineHeight + Metrics.GapLarge) });
        frame.RowDefinitions.Add(new RowDefinition());
        frame.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(Metrics.SettingsCategoryWidth) });
        frame.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(Metrics.GapLarge) });
        frame.ColumnDefinitions.Add(new ColumnDefinition());

        var title = TextV2(SettingsTextV2.Title, Metrics.PageTitle, LayoutColors.TextPrimary);
        title.FontWeight = FontWeights.Bold;
        Grid.SetColumnSpan(title, frame.ColumnDefinitions.Count);
        frame.Children.Add(title);

        var rail = new StackPanel { Spacing = Metrics.GapSmall };
        Grid.SetRow(rail, 1);
        frame.Children.Add(rail);
        foreach (var category in Enum.GetValues<CategoryV2>())
        {
            var label = TextV2(CategoryLabelV2(category), Metrics.Body, LayoutColors.TextTertiary);
            label.VerticalAlignment = VerticalAlignment.Center;
            var (button, surface) = ButtonV2(label);
            AutomationProperties.SetName(button, label.Text);
            _categoriesV2.Add(category, (button, surface, label));
            var pane = new StackPanel { Padding = SettingsViewportInsetsV2 };
            SettingsScroll.OwnBringIntoView(pane);
            _panesV2.Add(category, pane);
            button.GotFocus += (_, _) =>
            {
#if DEBUG_SERVER
                // The hidden XAML frame while Rust draws the page (focus can reach it before OnGettingFocus is hooked):
                // Rust keeps its place, and focus goes to its host.
                if (RustHoldsHiddenFocus(button)) return;
#endif
                SelectCategoryV2(category);
            };
            button.LostFocus += (_, _) => PaintCategoryV2(category);
            button.Click += (_, _) => EnterContentV2();
            rail.Children.Add(button);
        }

        var content = _contentV2 = new Grid();
        content.RowDefinitions.Add(new RowDefinition());
        content.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Metrics.GapMedium) });
        content.RowDefinitions.Add(new RowDefinition { Height = new GridLength(Metrics.SettingsDescriptionHeight) });
        Grid.SetRow(content, 1);
        Grid.SetColumn(content, 2);
        frame.Children.Add(content);
        _scrollV2 = new ScrollViewer
        {
            VerticalScrollBarVisibility = ScrollBarVisibility.Hidden,
            IsTabStop = false,
        };
        content.Children.Add(VerticalListFadeHost.Wrap(_scrollV2, Metrics.ButtonHeight + Metrics.GapSmall,
            new Thickness(-Metrics.FocusReach, -Metrics.GapSmall, -Metrics.FocusReach, Metrics.GapSmall - Metrics.GapMedium)));
        _descriptionV2 = TextV2(string.Empty, Metrics.Caption, LayoutColors.TextSecondary);
        _descriptionV2.MaxLines = LayoutTokens.SettingsDescriptionLines;
        _descriptionV2.TextWrapping = TextWrapping.Wrap;
        Grid.SetRow(_descriptionV2, 2);
        content.Children.Add(_descriptionV2);
        SelectCategoryV2(CategoryV2.Account);
    }

    private static string CategoryLabelV2(CategoryV2 category) => category switch
    {
        CategoryV2.Account => SettingsTextV2.Account,
        CategoryV2.Playback => SettingsTextV2.Playback,
        CategoryV2.Audio => SettingsTextV2.Audio,
        CategoryV2.Subtitles => SettingsTextV2.Subtitles,
        CategoryV2.Appearance => SettingsTextV2.Appearance,
        _ => SettingsTextV2.About,
    };

    private void SelectCategoryV2(CategoryV2 category,
        [System.Runtime.CompilerServices.CallerMemberName] string caller = "",
        [System.Runtime.CompilerServices.CallerLineNumber] int line = 0)
    {
        if (_scrollV2 is null || _descriptionV2 is null) return;
#if DEBUG_SERVER
        // navlog "focus": every change of the category and return target, with its caller.
        if (category != _categoryV2 || !ReferenceEquals(_returnTarget, _categoriesV2[category].Button))
            TraceFocus($"select category {category} from {caller}:{line}");
#endif
        var previous = _categoryV2;
        _categoryV2 = category;
        if (!ReferenceEquals(_scrollV2.Content, _panesV2[category]))
        {
            _scrollV2.Content = _panesV2[category];
            _scrollV2.ChangeView(null, 0, null, disableAnimation: true);
        }
        PaintCategoryV2(previous);
        PaintCategoryV2(category);
        _descriptionV2.Text = string.Empty;
        _returnTarget = _categoriesV2[category].Button;
    }

    private void PaintCategoryV2(CategoryV2 category)
    {
        var (button, surface, label) = _categoriesV2[category];
        bool focused = button.FocusState != FocusState.Unfocused;
        bool selected = category == _categoryV2;
        surface.Background = focused ? BrushV2(LayoutColors.FocusedFill) :
            BrushV2(LayoutColors.FillOnDark, selected ? LayoutColors.SelectedTabFillOpacity : 0);
        label.Foreground = BrushV2(focused ? LayoutColors.FocusedText : selected ? LayoutColors.TextPrimary : LayoutColors.TextTertiary);
        label.FontWeight = selected ? FontWeights.SemiBold : FontWeights.Normal;
    }

    private (Button Button, Border Surface) ButtonV2(UIElement content, double height, double radius)
    {
        var button = new Button { Height = height, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
        var surface = LayoutV2.Button(button, V2ButtonTemplateSource.Template, content, radius, null,
            new Thickness(Metrics.GapMedium, 0, Metrics.GapMedium, 0));
        return (button, surface);
    }

    private (Button Button, Border Surface) ButtonV2(UIElement content) =>
        ButtonV2(content, Metrics.ButtonHeight, Metrics.ButtonRadius);

    private void AddHeaderV2(CategoryV2 category, string title)
    {
        var header = TextV2(title.ToUpperInvariant(), Metrics.Caption, LayoutColors.TextTertiary);
        header.Margin = new Thickness(Metrics.GapMedium, Metrics.GapSmall, 0, Metrics.GapSmall);
        _headersV2.Add(header);
        _panesV2[category].Children.Add(header);
    }

    private RowV2 AddRowV2(CategoryV2 category, string title, string description, RowKindV2 kind,
        Action? select, Func<string?>? lockReason = null)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var label = TextV2(title, Metrics.Body, LayoutColors.TextPrimary);
        var value = TextV2(string.Empty, Metrics.Body, LayoutColors.TextQuaternary);
        label.VerticalAlignment = value.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(value, 1);
        grid.Children.Add(label);
        grid.Children.Add(value);
        TextBlock? chevron = null;
        if (kind == RowKindV2.Panel)
        {
            chevron = TextV2("›", Metrics.Body, LayoutColors.TextQuaternary);
            chevron.VerticalAlignment = VerticalAlignment.Center;
            chevron.Margin = new Thickness(Metrics.GapSmall, 0, 0, 0);
            Grid.SetColumn(chevron, 2);
            grid.Children.Add(chevron);
        }
        var (button, surface) = ButtonV2(grid);
        button.Margin = new Thickness(0, 0, 0, Metrics.GapSmall);
        var row = new RowV2(button, surface, label, value, chevron, description, lockReason, kind);
        _rowsV2.Add(button, row);
        _panesV2[category].Children.Add(button);
        button.GotFocus += (_, _) =>
        {
#if DEBUG_SERVER
            if (RustHoldsHiddenFocus(button)) return;
#endif
            _returnTarget = _rememberedV2[category] = button;
            SubPageRowFocused(button);
            PaintRowV2(row);
            if (_scrollV2 is { } scroller)
                FocusRetry.Until(this, () => !OwnsSettings || button.FocusState == FocusState.Unfocused ||
                    SettingsScroll.Reveal(scroller, _panesV2[category], button, animate: true));
        };
        button.LostFocus += (_, _) => PaintRowV2(row);
        _selectV2[button] = () =>
        {
            if (OwnsSettings && lockReason?.Invoke() is null) select?.Invoke();
        };
        button.Click += (_, _) => _selectV2[button]();
        PaintRowV2(row);
        return row;
    }

    private void PaintRowV2(RowV2 row)
    {
        bool focused = row.Button.FocusState != FocusState.Unfocused;
        var locked = row.LockReason?.Invoke();
        row.Surface.Opacity = locked is null ? 1 : focused ? LayoutTokens.SettingsLockedFocusedOpacity : LayoutTokens.SettingsLockedOpacity;
        row.Surface.Background = focused ? BrushV2(LayoutColors.FocusedFill) : BrushV2(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);
        row.Label.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Medium;
        row.Label.Foreground = BrushV2(row.Kind == RowKindV2.Destructive
            ? focused ? LayoutColors.DestructiveOnLight : LayoutColors.DestructiveOnDark
            : focused ? LayoutColors.FocusedText : LayoutColors.TextPrimary);
        row.Value.Foreground = BrushV2(focused ? LayoutColors.FocusedText : LayoutColors.TextQuaternary);
        if (row.Chevron is { } chevron) chevron.Foreground = row.Value.Foreground;
        AutomationProperties.SetName(row.Button, string.IsNullOrEmpty(row.Value.Text)
            ? row.Label.Text : row.Label.Text + ", " + row.Value.Text);
        if (focused && _descriptionV2 is { } description) description.Text = locked ?? row.Description;
    }

    private Button[] VisibleRowsV2() => VisibleRowsIn(_categoryV2);

    private Button[] VisibleRowsIn(CategoryV2 category) => _panesV2[category].Children.OfType<Button>()
        .Where(button => button.Visibility == Visibility.Visible).ToArray();

    private void EnterContentV2()
    {
        var rows = VisibleRowsV2();
        if (_rememberedV2.TryGetValue(_categoryV2, out var last) && rows.Contains(last)) FocusTarget(last);
        else if (rows.FirstOrDefault() is { } first) FocusTarget(first);
    }

    /// <summary>
    /// A choice row's panel: Rust's while the Rust page is open, a subtitle look picker's with the preview
    /// <paramref name="look"/> gives for each option; else the XAML OptionPanel with its <paramref name="sample"/>.
    /// </summary>
    private void ShowChoicesV2(Control row, Bale.Core.Settings.SettingsPickerModel model, Action<string> chosen,
        FrameworkElement? sample = null, Action<string>? preview = null,
        Func<string, Bale.Core.Settings.SubtitleAppearance>? look = null)
    {
#if DEBUG_SERVER
        if ((sample is null || look is not null) && OpenRustChoice(model, chosen, look)) return;
#endif
        PanelV2.ShowChoices(row, model, SettingsTextV2.ChoiceHint, chosen, sample, preview);
    }

    private bool BackV2()
    {
#if DEBUG_SERVER
        if (BackRust()) return true;
#endif
        if (FocusManager.GetFocusedElement() is Control row && _rowsV2.ContainsKey(row)) FocusTarget(_categoriesV2[_categoryV2].Button);
        else if (Frame.CanGoBack) Frame.GoBack();
        return true;
    }

    private void MoveFocusV2(KeyRoutedEventArgs e, int vertical, int horizontal)
    {
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var category = _categoriesV2[_categoryV2].Button;
        if (SettingsInput.IsWithin(focused, category))
        {
            if (horizontal > 0) EnterContentV2();
            if (vertical < 0 && _categoryV2 == CategoryV2.Account && BackBar.FocusFrom(category))
            {
                e.Handled = true;
                return;
            }
            if (vertical != 0)
            {
                var next = Math.Clamp((int)_categoryV2 + vertical, 0, _categoriesV2.Count - 1);
                FocusTarget(_categoriesV2[(CategoryV2)next].Button);
            }
        }
        else if (focused is Control row && _rowsV2.ContainsKey(row))
        {
            if (horizontal < 0) FocusTarget(category);
            if (vertical != 0)
            {
                var rows = VisibleRowsV2();
                var index = Array.IndexOf(rows, row as Button);
                if (index >= 0) FocusTarget(rows[Math.Clamp(index + vertical, 0, rows.Length - 1)]);
            }
        }
        else return;

        e.Handled = vertical != 0 || horizontal != 0 || e.Key == VirtualKey.Tab;
    }

    private static Thickness SettingsViewportInsetsV2 =>
        new(Metrics.FocusReach, Metrics.GapSmall, Metrics.FocusReach, Metrics.GapSmall);

    private static TextBlock TextV2(string text, LayoutText font, uint color) => new()
    {
        Text = text,
        FontFamily = LayoutV2.Inter,
        FontSize = font.Size,
        LineHeight = font.LineHeight,
        LineStackingStrategy = LineStackingStrategy.BlockLineHeight,
        Foreground = BrushV2(color),
    };

    private static SolidColorBrush BrushV2(uint argb, double opacity = 1) =>
        new(Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb)) { Opacity = opacity };
}
