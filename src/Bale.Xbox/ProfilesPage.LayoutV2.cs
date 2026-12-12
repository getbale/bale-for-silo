using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox;

/// <summary>Who's watching and Manage profiles: layout and D-pad movement (ui-pages.md B.2 item 10).</summary>
public sealed partial class ProfilesPage
{
    private sealed record Tile(Button Button, ProfileView View, FrameworkElement Cell, int Row, double Centre);

    private static readonly SolidColorBrush NameInk = PillChrome.Brush(LayoutColors.TextTertiary);
    private static readonly SolidColorBrush ManageInk = PillChrome.Brush(LayoutColors.TextSecondary);
    private static readonly SolidColorBrush ErrorInk = PillChrome.Brush(LayoutColors.DestructiveOnDark);
    private static readonly SolidColorBrush AddFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);
    private static readonly SolidColorBrush BadgeFill = PillChrome.Brush(LayoutColors.PanelSurface);

    private readonly List<Tile> _tiles = [];
    private readonly StackPanel _block = new() { VerticalAlignment = VerticalAlignment.Center };
    private readonly StackPanel _rows = new() { HorizontalAlignment = HorizontalAlignment.Center };
    private readonly ScrollViewer _scroller = new();
    private readonly TextBlock _title = new();
    private readonly TextBlock _subtitle = new();
    private readonly TextBlock _inlineError = new() { Visibility = Visibility.Collapsed };
    private string? _accountName;

    private void BuildLayout()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        TopBar.Attach(this, tagline: "a client for Silo");
        TopBar.ShowBack = false;

        Line(_title, tokens.PageTitle, LayoutV2.White);
        _title.FontWeight = FontWeights.Bold;
        Line(_subtitle, tokens.Body, LayoutV2.CaptionColor);
        _subtitle.Margin = LayoutV2.TopGap(tokens.GapSmall);
        _rows.Margin = LayoutV2.TopGap(2 * tokens.GapLarge);
        _rows.Spacing = tokens.GapLarge;
        _inlineError.FontFamily = LayoutV2.Inter;
        _inlineError.FontSize = tokens.Body.Size;
        _inlineError.LineHeight = tokens.Body.LineHeight;
        _inlineError.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        _inlineError.TextWrapping = TextWrapping.WrapWholeWords;
        _inlineError.TextAlignment = TextAlignment.Center;
        _inlineError.Foreground = ErrorInk;
        _inlineError.Margin = new Thickness(tokens.ContentLeft, tokens.GapMedium, tokens.ContentLeft, 0);
        AutomationProperties.SetLiveSetting(_inlineError, Windows.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        foreach (var child in new UIElement[] { _title, _subtitle, _rows, _inlineError }) _block.Children.Add(child);
        _block.Padding = new Thickness(0, 0, 0, tokens.Caption.LineHeight);

        _scroller.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
        _scroller.HorizontalScrollMode = ScrollMode.Disabled;
        _scroller.IsTabStop = false;
        _scroller.Content = _block;
        SettingsScroll.OwnBringIntoView(_block);
        // The block scrolls before it would meet the buttons.
        PickerPanel.Children.Insert(0, VerticalListFadeHost.Wrap(_scroller, tokens.ButtonHeight + tokens.GapSmall,
            new Thickness(0, tokens.TopBarBottom, 0, tokens.Platform.Height - layout.PickerBottom)));

        PickerActions.Spacing = tokens.GapMedium;
        PickerActions.Margin = new Thickness(tokens.ContentLeft, 0, tokens.ContentLeft, tokens.Platform.Height - tokens.SafeBottom);
        var template = ButtonTemplateSource.Template;
        PillButton.Labelled(ManageButton, template, LucidePaths.Pencil);
        PillButton.Labelled(ChangeAccountButton, template, LucidePaths.ArrowLeftRight);
        PillButton.Labelled(SignOutButton, template, LucidePaths.LogOut);
        PillButton.Labelled(DoneButton, template, LucidePaths.Check);
        ShowHeading(managing: false);

        static void Line(TextBlock text, LayoutText type, Brush ink)
        {
            text.FontFamily = LayoutV2.Inter;
            LayoutV2.TextLine(text, type);
            text.Foreground = ink;
            text.TextAlignment = TextAlignment.Center;
        }
    }

    private void ShowHeading(bool managing)
    {
        _title.Text = managing ? "Manage profiles" : "Who's watching?";
        _subtitle.Text = managing ? "Choose a profile to change it." : string.IsNullOrEmpty(_accountName) ? string.Empty : $"Signed in as {_accountName}";
        _subtitle.Foreground = managing ? ManageInk : LayoutV2.CaptionColor;
        TopBar.ShowBack = managing;
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    private void BuildTiles(IReadOnlyList<ProfileView> views)
    {
        ClearTiles();
        for (var start = 0; start < views.Count; start += ProfilesLayout.PickerColumns)
        {
            var row = views.Skip(start).Take(ProfilesLayout.PickerColumns).ToArray();
            // rail-layout: non-card — wrapped rows of profiles, centred.
            var panel = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
            for (var column = 0; column < row.Length; column++)
            {
                var tile = BuildTile(row[column], _tiles.Count, start / ProfilesLayout.PickerColumns, column - (row.Length - 1) / 2.0);
                _tiles.Add(tile);
                panel.Children.Add(tile.Cell);
            }
            _rows.Children.Add(panel);
        }
    }

    private void ClearTiles()
    {
        _rows.Children.Clear();
        _tiles.Clear();
    }

    private Tile BuildTile(ProfileView view, int index, int row, double centre)
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var size = layout.PictureSize;

        var picture = new Grid();
        Border? badge = null;
        Viewbox? restPencil = null, focusedPencil = null;
        if (view.IsAdd)
        {
            picture.Children.Add(new Ellipse { Fill = AddFill });
            var plus = LucideIcon.Create(LucidePaths.Plus, layout.AddIconSize, ProfilesLayout.AddStroke, PillChrome.Ink(LayoutColors.TextSecondary));
            plus.HorizontalAlignment = HorizontalAlignment.Center;
            plus.VerticalAlignment = VerticalAlignment.Center;
            picture.Children.Add(plus);
        }
        else picture.Children.Add(ProfilePicture.Of(view, size));
        if (view.IsManaging && !view.IsAdd)
        {
            restPencil = Pencil(LayoutColors.TextPrimary);
            focusedPencil = Pencil(LayoutColors.FocusedText);
            badge = new Border
            {
                Width = layout.BadgeSize,
                Height = layout.BadgeSize,
                CornerRadius = new CornerRadius(layout.BadgeSize / 2),
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Bottom,
                Child = new Grid { Children = { restPencil, focusedPencil } },
            };
        }

        var button = new Button { Width = size, Height = size, HorizontalAlignment = HorizontalAlignment.Center };
        LayoutV2.Button(button, ButtonTemplateSource.Template, picture, size / 2, null, new Thickness(0));
        // Over the button's chrome, whose round corners would clip it.
        if (badge is not null && button.Content is Grid layers) layers.Children.Add(badge);
        AutomationProperties.SetName(button, view.AccessibleName);

        var name = new TextBlock { Text = view.Name, FontFamily = LayoutV2.Inter, MaxWidth = layout.TileWidth };
        LayoutV2.TextLine(name, tokens.Body);
        var caption = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            HorizontalAlignment = HorizontalAlignment.Center,
            Margin = LayoutV2.TopGap(tokens.GapMedium),
            Spacing = layout.LockGap,
        };
        Viewbox? restLock = null, focusedLock = null;
        if (view.IsLocked)
        {
            restLock = Lock(LayoutColors.TextTertiary);
            focusedLock = Lock(LayoutColors.TextPrimary);
            caption.Children.Add(new Grid { Children = { restLock, focusedLock } });
            name.MaxWidth -= layout.LockSize + layout.LockGap;
        }
        caption.Children.Add(name);

        var cell = new StackPanel { Width = layout.TileWidth, Children = { button, caption } };
        var tile = new Tile(button, view, cell, row, centre);
        button.GotFocus += (_, _) =>
        {
            _lastProfileIndex = index;
            _focusInUtilities = false;
            Paint(true);
            FocusRetry.Until(PickerPanel, () => !_active || button.FocusState == FocusState.Unfocused || Reveal(tile));
        };
        button.LostFocus += (_, _) => Paint(false);
        button.Click += (_, _) => OnProfileClick(view);
        Paint(false);
        return tile;

        Viewbox Pencil(uint ink)
        {
            var icon = LucideIcon.Create(LucidePaths.Pencil, layout.BadgeIconSize, ink: PillChrome.Ink(ink));
            icon.HorizontalAlignment = HorizontalAlignment.Center;
            icon.VerticalAlignment = VerticalAlignment.Center;
            return icon;
        }

        Viewbox Lock(uint ink)
        {
            var icon = LucideIcon.Create(LucidePaths.Lock, layout.LockSize, ProfilesLayout.LockStroke, PillChrome.Ink(ink));
            icon.VerticalAlignment = VerticalAlignment.Center;
            return icon;
        }

        // Nothing scales: the focus line, and the name in white semibold.
        void Paint(bool focused)
        {
            name.Foreground = focused ? LayoutV2.White : NameInk;
            name.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Normal;
            if (badge is not null) badge.Background = focused ? LayoutV2.White : BadgeFill;
            if (restPencil is not null) restPencil.Opacity = focused ? 0 : 1;
            if (focusedPencil is not null) focusedPencil.Opacity = focused ? 1 : 0;
            if (restLock is not null) restLock.Opacity = focused ? 0 : 1;
            if (focusedLock is not null) focusedLock.Opacity = focused ? 1 : 0;
        }
    }

    /// <summary>The first row shows the heading too.</summary>
    private bool Reveal(Tile tile)
    {
        if (tile.Row > 0) return SettingsScroll.Reveal(_scroller, _block, tile.Cell, animate: true, pivot: false);
        if (_scroller.ViewportHeight <= 0) return false;
        if (_scroller.ScrollableHeight > 0) _scroller.ChangeView(null, 0, null, disableAnimation: false);
        return true;
    }

    private bool FocusProfile(int index, FocusState state = FocusState.Programmatic) =>
        _tiles.ElementAtOrDefault(index)?.Button.Focus(state) == true;

    private void RestoreProfileFocus() => FocusRetry.Until(PickerPanel,
        () => !_active || PickerPanel.Visibility != Visibility.Visible || PinPrompt.IsOpen || FocusProfile(_lastProfileIndex));

    private Button[] Actions() => PickerActions.Children.OfType<Button>().Where(button => button.Visibility == Visibility.Visible).ToArray();

    private bool FocusAction(FocusState state) =>
        (_lastAction is { Visibility: Visibility.Visible } last ? last : Actions().FirstOrDefault())?.Focus(state) == true;

    private void OnPickerActionFocus(object sender, RoutedEventArgs e)
    {
        _focusInUtilities = true;
        _lastAction = sender as Control;
    }

    /// <summary>Up and Down move between the rows of profiles and the buttons, Left and Right inside one.</summary>
    private void OnPickerPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        var (x, y) = Direction(e.Key);
        if (x == 0 && y == 0) return;
        e.Handled = true;
        if (FocusManager.GetFocusedElement() is not Button focused) return;

        var index = _tiles.FindIndex(tile => ReferenceEquals(tile.Button, focused));
        if (index >= 0)
        {
            var tile = _tiles[index];
            if (x != 0)
            {
                if (_tiles.ElementAtOrDefault(index + x)?.Row == tile.Row) FocusProfile(index + x, FocusState.Keyboard);
            }
            else if (_tiles.Where(other => other.Row == tile.Row + y).MinBy(other => Math.Abs(other.Centre - tile.Centre)) is { } next)
                next.Button.Focus(FocusState.Keyboard);
            else if (y > 0) FocusAction(FocusState.Keyboard);
            else BackBar.FocusFrom(focused);
            return;
        }

        var actions = Actions();
        var action = Array.IndexOf(actions, focused);
        if (action < 0) RestoreFocus();
        else if (x != 0) actions.ElementAtOrDefault(action + x)?.Focus(FocusState.Keyboard);
        else if (y < 0 && !FocusProfile(_lastProfileIndex, FocusState.Keyboard)) BackBar.FocusFrom(focused);
    }
}
