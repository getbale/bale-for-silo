using Bale.Core.Connection;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>Change account's two columns and their rows (ui-pages.md B.2 item 10).</summary>
public sealed partial class ChangeAccountPage
{
    private static readonly SolidColorBrush ShownFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.SelectedTabFillOpacity);
    private static readonly SolidColorBrush RestFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);
    private static readonly SolidColorBrush CircleFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.PillFillOpacity);
    private static readonly SolidColorBrush FocusedCircleFill = PillChrome.Brush(0xFFD9DBDF); // the generator's focused initial
    private static readonly SolidColorBrush FocusedFill = PillChrome.Brush(LayoutColors.FocusedFill);
    private static readonly SolidColorBrush FocusedInk = PillChrome.Brush(LayoutColors.FocusedText);
    private static readonly SolidColorBrush TertiaryInk = PillChrome.Brush(LayoutColors.TextTertiary);
    private static readonly SolidColorBrush FocusedCaptionInk = PillChrome.Brush(0xFF555555);

    private readonly StackPanel _railRows = new();
    private readonly StackPanel _paneRows = new();
    private readonly ScrollViewer _railScroller = new();
    private readonly ScrollViewer _paneScroller = new();
    private readonly Dictionary<Button, Action> _paintRail = [];
    private Button _addServer = null!;
    // The two columns' hosts: what the Rust page draws instead, with the title.
    private readonly List<FrameworkElement> _columnHosts = [];

    private void BuildLayout()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        TopBar.Attach(this, tagline: "a client for Silo");
        Title.FontFamily = ErrorText.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(Title, tokens.PageTitle);
        Title.FontWeight = FontWeights.Bold;
        Title.Foreground = LayoutV2.White;
        Title.Margin = new Thickness(tokens.ContentLeft, tokens.SearchHeaderTop, 0, 0);
        LayoutV2.TextLine(ErrorText, tokens.Caption);
        ErrorText.Foreground = PillChrome.Brush(LayoutColors.DestructiveOnDark);
        // In the gap over the accounts, clear of both columns.
        ErrorText.VerticalAlignment = VerticalAlignment.Top;
        ErrorText.Margin = new Thickness(layout.AccountsLeft, layout.AccountsTop - tokens.GapLarge, 0, 0);
        ErrorText.Width = tokens.ContentRight - layout.AccountsLeft;

        Column(_railScroller, _railRows, tokens.ContentLeft, tokens.SettingsCategoryWidth, tokens.ButtonHeight);
        Column(_paneScroller, _paneRows, layout.AccountsLeft, tokens.ContentRight - layout.AccountsLeft, layout.AccountRowHeight);
        // Every account as wide as the widest one needs.
        _paneRows.HorizontalAlignment = HorizontalAlignment.Left;

        void Column(ScrollViewer scroller, StackPanel rows, double left, double width, double rowHeight)
        {
            var reach = tokens.FocusReach;
            scroller.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
            scroller.HorizontalScrollMode = ScrollMode.Disabled;
            scroller.IsTabStop = false;
            scroller.Width = width + 2 * reach;
            scroller.Content = rows;
            rows.Spacing = tokens.GapSmall;
            rows.Padding = new Thickness(reach, tokens.GapSmall, reach, reach);
            SettingsScroll.OwnBringIntoView(rows);
            var host = VerticalListFadeHost.Wrap(scroller, rowHeight + tokens.GapSmall,
                new Thickness(left - reach, layout.AccountsTop - tokens.GapSmall, 0, tokens.Platform.Height - tokens.SafeBottom - reach));
            host.HorizontalAlignment = HorizontalAlignment.Left;
            Root.Children.Add(host);
            _columnHosts.Add(host);
        }
    }

    /// <summary>A server, or "Add a server": a pill, filled while its accounts are shown.</summary>
    private Button RailRow(string name, string? serverId, Action select)
    {
        var tokens = LayoutV2.Tokens;
        var label = Text(name, tokens.Body);
        UIElement content = label;
        Grid? icons = null;
        if (serverId is null)
        {
            var row = new Grid { ColumnSpacing = tokens.GapSmall };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition());
            icons = Icons(LucidePaths.Plus, LayoutColors.TextTertiary);
            row.Children.Add(icons);
            Grid.SetColumn(label, 1);
            row.Children.Add(label);
            content = row;
        }
        var button = new Button { Height = tokens.ButtonHeight, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
        var surface = LayoutV2.Button(button, ButtonTemplateSource.Template, content, tokens.ButtonRadius, null,
            new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0));
        AutomationProperties.SetName(button, name);
        _paintRail[button] = Paint;
        Paint();
        Wire(button, _railScroller, _railRows, Paint, select);
        return button;

        void Paint()
        {
            var focused = button.FocusState != FocusState.Unfocused;
            var shown = serverId is not null && serverId == _shownServerId;
            surface.Background = focused ? FocusedFill : shown ? ShownFill : null;
            label.Foreground = focused ? FocusedInk : shown ? LayoutV2.White : TertiaryInk;
            label.FontWeight = shown ? FontWeights.SemiBold : FontWeights.Normal;
            if (icons is not null) ShowIcon(icons, focused);
        }
    }

    /// <summary>An account, or "Add an account" (no initial).</summary>
    private Button AccountRow(string name, string? detail, string? initial, bool current, Action select, out TextBlock detailText)
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var size = tokens.TabHeight;
        TextBlock? letter = null;
        Grid? plus = null, check = null;
        UIElement mark;
        if (initial is not null)
        {
            mark = letter = Text(initial, tokens.Body);
            letter.FontWeight = FontWeights.SemiBold;
            letter.HorizontalAlignment = HorizontalAlignment.Center;
        }
        else mark = plus = Icons(LucidePaths.Plus, LayoutColors.TextPrimary);
        var circle = new Border { Width = size, Height = size, CornerRadius = new CornerRadius(size / 2), VerticalAlignment = VerticalAlignment.Center, Child = mark };

        var label = Text(name, tokens.Body);
        // Holds the name's focused width, so focus never changes the rows' width.
        var reserve = Text(name, tokens.Body);
        reserve.FontWeight = FontWeights.SemiBold;
        reserve.Opacity = 0;
        AutomationProperties.SetAccessibilityView(reserve, AccessibilityView.Raw);
        // The count is always there, collapsed without one, so a refreshed count can fill it in place.
        var caption = detailText = Text(detail ?? string.Empty, tokens.Caption);
        caption.Visibility = detail is null ? Visibility.Collapsed : Visibility.Visible;
        caption.Margin = new Thickness(tokens.GapLarge, 0, 0, 0);

        var content = new Grid();
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition());
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        // The check's place is kept on every row, so the counts line up.
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(layout.AccountRowGap + SignInLayout.Xbox.IconSize) });
        content.Children.Add(circle);
        reserve.Margin = label.Margin = new Thickness(layout.AccountRowGap, 0, 0, 0);
        Grid.SetColumn(reserve, 1);
        content.Children.Add(reserve);
        Grid.SetColumn(label, 1);
        content.Children.Add(label);
        Grid.SetColumn(caption, 2);
        content.Children.Add(caption);
        if (current)
        {
            check = Icons(LucidePaths.Check, LayoutColors.TextPrimary);
            check.HorizontalAlignment = HorizontalAlignment.Right;
            Grid.SetColumn(check, 3);
            content.Children.Add(check);
        }

        var button = new Button { Height = layout.AccountRowHeight, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
        var surface = LayoutV2.Button(button, ButtonTemplateSource.Template, content, layout.AccountRowHeight / 2, RestFill,
            new Thickness(layout.AccountRowPaddingLeft, 0, layout.AccountRowPaddingRight, 0));
        Paint();
        Wire(button, _paneScroller, _paneRows, Paint, select);
        return button;

        void Paint()
        {
            var focused = button.FocusState != FocusState.Unfocused;
            surface.Background = focused ? FocusedFill : RestFill;
            circle.Background = focused ? FocusedCircleFill : CircleFill;
            label.Foreground = focused ? FocusedInk : LayoutV2.White;
            label.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Medium;
            caption.Foreground = focused ? FocusedCaptionInk : TertiaryInk;
            if (letter is not null) letter.Foreground = label.Foreground;
            if (plus is not null) ShowIcon(plus, focused);
            if (check is not null) ShowIcon(check, focused);
        }
    }

    private void Wire(Button button, ScrollViewer scroller, StackPanel rows, Action paint, Action select)
    {
        button.GotFocus += (_, _) =>
        {
            paint();
            OnRowGotFocus(button);
            FocusRetry.Until(Root, () => !_active || button.FocusState == FocusState.Unfocused
                || SettingsScroll.Reveal(scroller, rows, button, animate: true));
        };
        button.LostFocus += (_, _) => paint();
        button.Click += (_, _) => select();
    }

    /// <summary>The icon in its rest and focused inks: a Path takes its ink when it is made.</summary>
    private static Grid Icons(string path, uint restInk)
    {
        var size = SignInLayout.Xbox.IconSize;
        var icons = new Grid { HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        icons.Children.Add(LucideIcon.Create(path, size, ink: PillChrome.Ink(restInk)));
        icons.Children.Add(LucideIcon.Create(path, size, ink: PillChrome.Ink(LayoutColors.FocusedText)));
        return icons;
    }

    private static void ShowIcon(Grid icons, bool focused)
    {
        icons.Children[0].Opacity = focused ? 0 : 1;
        icons.Children[1].Opacity = focused ? 1 : 0;
    }

    private static TextBlock Text(string text, LayoutText font)
    {
        var block = new TextBlock { Text = text, FontFamily = LayoutV2.Inter };
        LayoutV2.TextLine(block, font);
        block.VerticalAlignment = VerticalAlignment.Center;
        return block;
    }
}
