using System.Globalization;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

internal sealed record OverlayMenuRow(string Label, Action Choose, string? Value = null,
    bool DrillIn = false, bool Selected = false, bool Enabled = true, bool Muted = false,
    bool Heading = false, bool Destructive = false);

/// <summary>The shared layout v2 surface. The callers own the actions and restoring the opener.</summary>
public sealed partial class OverlayMenuPanel : UserControl
{
    private static readonly Color FillColor = Color.FromArgb(255, 28, 30, 35);
    private static readonly SolidColorBrush Fill = new(FillColor);
    private static readonly SolidColorBrush FocusText = new(Color.FromArgb(255, 17, 17, 17));
    private static readonly SolidColorBrush CountText = new(Color.FromArgb(255, 138, 142, 150));
    // ui-spec §2.2: picker details use the tertiary text colour at rest; on the white focused row they darken.
    private static readonly SolidColorBrush RestDetails = new(Color.FromArgb(255, 200, 204, 210));
    private static readonly SolidColorBrush FocusDetails = new(Color.FromArgb(255, 85, 85, 85));
    private static readonly SolidColorBrush Transparent = new(Colors.Transparent);

    // The selected row's check: the viewer's accent mark (ProfileAccent), as the other accent marks.
    private static SolidColorBrush AccentBrush() => new(LayoutV2.FromArgb(ProfileAccent.Mark));

    private readonly List<Button> _buttons = [];
    private readonly List<double> _rowHeights = [];
    private UIElement? _root;
    private Func<Rect>? _anchor;
    private Control? _focusTarget;
    private string? _title;
    private bool _cardAnchor;
    private bool _backPressed;
    private bool _belowAnchor;
    private int _firstRow;
    private int _focusedRow;
    private int _dividerBefore;
    private int _generation;
    private OverlayMenuLayout _layout;
    internal HomeSectionsLayout? HomeLayout { get; set; }

    public OverlayMenuPanel()
    {
        InitializeComponent();
        Unloaded += (_, _) => Hide();
        SizeChanged += (_, _) => Position();
    }

    internal bool IsOpen => Visibility == Visibility.Visible;
    internal Control? FocusTarget => _focusTarget;
    internal event Action? Dismissed;

    /// <summary>
    /// Opens the menu. With <see cref="UseRust"/> the Rust panel draws it; when that panel can't open, the menu closes
    /// at once, a toast says "This couldn't open" and false comes back, so the caller keeps focus on its opener
    /// (behavior-spec ST-6a: no second, XAML-drawn copy).
    /// </summary>
    internal bool Show(string? title, IReadOnlyList<OverlayMenuRow> rows, Func<Rect> anchor,
        int initialRow = 0, bool drillIn = false, bool cardAnchor = false, int dividerBefore = 0, bool belowAnchor = false)
    {
        Hide();
        _title = title;
        _anchor = anchor;
        _cardAnchor = cardAnchor;
        _belowAnchor = belowAnchor;
        _dividerBefore = dividerBefore;
        var tokens = LayoutV2.Tokens;
        Scrim.Background = new SolidColorBrush(Colors.Black) { Opacity = LayoutTokens.MenuScrimOpacity };
        Surface.Background = Fill;
        Surface.CornerRadius = new CornerRadius(tokens.PanelRadius);
        ShadowMask.RadiusX = ShadowMask.RadiusY = tokens.PanelRadius;
        Contents.Margin = new Thickness(tokens.MenuPanelPadding);
        Header.Margin = new Thickness(tokens.GapMedium, tokens.MenuHeaderTopInset, tokens.GapMedium, 0);
        Header.Spacing = tokens.GapSmall;
        Header.Height = tokens.MenuHeaderHeight - tokens.MenuHeaderTopInset;
        Title.Text = (drillIn ? "‹  " : string.Empty) + (title ?? "Card actions");
        Title.MaxWidth = tokens.MenuPanelInnerWidth - 2 * tokens.GapMedium - 2 * tokens.GapLarge;
        Title.FontWeight = FontWeights.SemiBold;
        Title.VerticalAlignment = Count.VerticalAlignment = VerticalAlignment.Top;
        Count.Margin = LayoutV2.TopGap(tokens.Heading.LineHeight - tokens.Body.LineHeight);
        LayoutV2.TextLine(Title, tokens.Heading);
        LayoutV2.TextLine(Count, tokens.Body);
        Title.FontFamily = Count.FontFamily = LayoutV2.Inter;
        Title.Foreground = LayoutV2.White;
        Count.Foreground = CountText;
        Count.Text = rows.Count(row => !row.Heading).ToString(CultureInfo.CurrentCulture);
        AutomationProperties.SetName(Panel, title ?? "Card actions");

        TopFade.Fill = Fade(top: true);
        BottomFade.Fill = Fade(top: false);
        for (var index = 0; index < rows.Count; index++) AddRow(rows[index], index);

        _focusTarget = _buttons.ElementAtOrDefault(initialRow) is { IsEnabled: true } chosen
            ? chosen : _buttons.FirstOrDefault(button => button.IsEnabled);
        _focusedRow = _focusTarget is Button button ? _buttons.IndexOf(button) : 0;
        Visibility = Visibility.Visible;
        SurfaceShadow.Attach(ShadowHost, ShadowMask, LayoutV2.FloatingSurfaceShadow);
        _root = Window.Current.Content;
        if (_root is not null) _root.GettingFocus += OnRootGettingFocus;
        var generation = _generation;
        if (OpenRust(rows, drillIn))
        {
            var host = _rustHost!;
            FocusRetry.Until(this, () => generation != _generation || (Position() &&
                host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
            return true;
        }
        if (UseRust)
        {
            Log.Info($"Overlay menu: the Rust panel didn't open ({title ?? "Card actions"})");
            Hide();
            Toasts.Show("This couldn't open");
            return false;
        }
        FocusRetry.Until(this, () => generation != _generation || (Position() &&
            (_focusTarget is null || FocusRow(_focusTarget, FocusState.Programmatic))));
        return true;
    }

    internal void Hide(Control? returnFocus = null)
    {
        _generation++;
        if (_root is not null) _root.GettingFocus -= OnRootGettingFocus;
        _root = null;
        // Hand off focus while the menu host is still eligible. Collapsing it while focused lets XAML pick a successor.
        if (returnFocus is not null)
        {
#if DEBUG_SERVER
            var menuHadFocus = SettingsInput.IsWithin(FocusManager.GetFocusedElement() as DependencyObject, this);
            var took = returnFocus.Focus(FocusState.Programmatic);
            DebugNavigationHistory.Shared.Add("focus", $"grid menu handoff: menu focused={menuHadFocus} focus accepted={took} grid focused={ReferenceEquals(FocusManager.GetFocusedElement(), returnFocus)}");
#else
            returnFocus.Focus(FocusState.Programmatic);
#endif
        }
        CloseRust();
        Visibility = Visibility.Collapsed;
#if DEBUG_SERVER
        if (returnFocus is not null)
            DebugNavigationHistory.Shared.Add("focus", $"grid menu collapsed: grid focused={ReferenceEquals(FocusManager.GetFocusedElement(), returnFocus)}");
#endif
        UiShadow.Detach(ShadowHost);
        Rows.Children.Clear();
        _buttons.Clear();
        _rowHeights.Clear();
        _anchor = null;
        _focusTarget = null;
        _firstRow = 0;
        _backPressed = false;
    }

    private bool Position()
    {
        if (!IsOpen || _anchor is null || ActualWidth <= 0 || ActualHeight <= 0) return false;
        try
        {
            var tokens = LayoutV2.Tokens;
            var anchor = _anchor();
            _layout = _cardAnchor
                ? OverlayMenuLayout.ForCard(tokens, anchor.Left, anchor.Top, anchor.Width, _rowHeights)
                : _belowAnchor ? OverlayMenuLayout.ForCalendarFilter(tokens, anchor.Bottom, _rowHeights, hasHeader: _title is not null)
                : OverlayMenuLayout.ForDetail(tokens, anchor.Bottom, _rowHeights, hasHeader: true,
                    dividerHeight: _dividerBefore > 0 ? tokens.GapSmall : 0);
            if (HomeLayout is { } home)
                _layout = home.Panel(anchor.Top, anchor.Width, _rowHeights);
            Header.Visibility = _title is not null || _layout.IsCapped ? Visibility.Visible : Visibility.Collapsed;
            Count.Visibility = _layout.IsCapped ? Visibility.Visible : Visibility.Collapsed;
            if (_dividerBefore > 0)
            {
                Rows.Children[_dividerBefore].Visibility = _layout.IsCapped ? Visibility.Collapsed : Visibility.Visible;
            }
            Panel.Margin = new Thickness(_layout.Left, _layout.Top, 0, 0);
            Panel.Width = _layout.Width;
            Panel.Height = _layout.Height;
            ViewportFrame.Height = _layout.RowsHeight;
            UpdateViewport(tokens);
            if (RustShown)
            {
                SendRust();
                return true;
            }
            return Panel.ActualWidth > 0 && Panel.ActualHeight > 0;
        }
        catch (Exception error)
        {
            Log.Error("Layout v2 menu placement", error);
            Dismissed?.Invoke();
            return false;
        }
    }

    private void UpdateViewport(LayoutTokens tokens)
    {
        if (_layout.Width <= 0) return;
        var window = _layout.Viewport(tokens, _rowHeights, _firstRow, _focusedRow);
        _firstRow = window.FirstRow;
        double inset = tokens.Snap((_layout.RowsHeight - window.Height) / 2);
        Viewport.Height = window.Height;
        Viewport.Margin = LayoutV2.TopGap(inset);
        Viewport.Clip = new RectangleGeometry { Rect = new Rect(0, 0, tokens.MenuPanelInnerWidth, window.Height) };
        Canvas.SetTop(Rows, -window.Offset);
        // Each hint is half of the row it cuts, so rows of mixed heights give hints of different heights.
        TopFade.Height = window.HintAbove;
        BottomFade.Height = window.HintBelow;
        TopFade.Margin = LayoutV2.TopGap(inset);
        BottomFade.Margin = new Thickness(0, 0, 0, _layout.RowsHeight - window.Height - inset);
        TopFade.Visibility = window.ShowAbove ? Visibility.Visible : Visibility.Collapsed;
        BottomFade.Visibility = window.ShowBelow ? Visibility.Visible : Visibility.Collapsed;
    }

    private void AddRow(OverlayMenuRow row, int index)
    {
        var tokens = LayoutV2.Tokens;
        var width = tokens.MenuPanelInnerWidth;
        if (_dividerBefore > 0 && index == _dividerBefore)
        {
            Rows.Children.Add(new Grid
            {
                Height = tokens.GapSmall,
                Children =
                {
                    new Border
                    {
                        Height = LayoutTokens.MenuDividerLine,
                        Background = new SolidColorBrush(Color.FromArgb(26, 255, 255, 255)),
                        Margin = new Thickness(tokens.GapSmall, 0, tokens.GapSmall, 0),
                        VerticalAlignment = VerticalAlignment.Center,
                    },
                },
            });
        }

        // ui-spec §B.3 (owner 12-03, option C): a row with details shows the choice on top (body) and its details below
        // (caption) in a 24u row, each line cut with an ellipsis only when longer than the row; a row without stays one 20u line.
        var details = string.IsNullOrWhiteSpace(row.Value) ? null : row.Value;
        var height = tokens.MenuRowHeightFor(details is not null);
        if (HomeLayout is not null)
            height = row.Heading ? tokens.Caption.LineHeight + 2 * tokens.GapSmall
                : details is null ? tokens.ButtonHeight : height;
        _rowHeights.Add(height);
        var button = new Button { Height = height, Width = width, IsEnabled = row.Enabled && !row.Heading };
        var mark = RowText(row.Selected ? "✓" : row.DrillIn ? "›" : string.Empty, row.Selected ? AccentBrush() : LayoutV2.White);
        mark.TextAlignment = TextAlignment.Center;
        mark.FontWeight = row.Selected ? FontWeights.Bold : FontWeights.Normal;
        TextBlock label;
        TextBlock? detail = null;
        FrameworkElement textColumn;
        if (details is null)
        {
            textColumn = label = RowText(row.Label, LayoutV2.White);
        }
        else
        {
            label = LineText(row.Label, tokens.Body, LayoutV2.White);
            detail = LineText(details, tokens.Caption, RestDetails);
            textColumn = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { label, detail } };
        }
        if (row.Selected || row.DrillIn) textColumn.Margin = new Thickness(0, 0, tokens.GapSmall, 0);
        // A muted row (nothing to do yet, e.g. Reset filters) stays focusable and choosable, dimmed as LibraryPanelRow's.
        var rowBody = new Grid { Opacity = !row.Enabled ? 0.4 : row.Muted ? 0.45 : 1 };
        rowBody.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        rowBody.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(tokens.ButtonIconSize) });
        Grid.SetColumn(mark, 1);
        rowBody.Children.Add(textColumn);
        rowBody.Children.Add(mark);
        button.MinWidth = button.MinHeight = 0;
        button.Template = TemplateSource.Template;
        button.UseSystemFocusVisuals = false;
        var chrome = new Border
        {
            Child = rowBody,
            // A focused row is a pill, like every pill: its radius is half its height.
            CornerRadius = new CornerRadius(tokens.MenuRowRadius(height)),
            Padding = new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0),
            Background = Transparent,
        };
        button.Content = chrome;
        AutomationProperties.SetName(button, string.Join(", ", new[] { row.Label, row.Value, row.Selected ? "Selected" : null }
            .Where(text => !string.IsNullOrWhiteSpace(text))));
        void UpdateColors(bool focused)
        {
            chrome.Background = focused ? LayoutV2.White : Transparent;
            label.Foreground = focused ? FocusText : LayoutV2.White;
            label.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Normal;
            if (detail is not null) detail.Foreground = focused ? FocusDetails : RestDetails;
            if (!row.Selected) mark.Foreground = label.Foreground;
        }
        button.GotFocus += (_, _) =>
        {
            _focusTarget = button;
            _focusedRow = index;
            UpdateViewport(tokens);
            UpdateColors(true);
        };
        button.LostFocus += (_, _) => UpdateColors(false);
        button.Click += (_, _) => { if (IsOpen) row.Choose(); };
        _buttons.Add(button);
        Rows.Children.Add(button);
    }

    private static TextBlock RowText(string text, Brush foreground)
    {
        var label = new TextBlock { Text = text, Foreground = foreground };
        LayoutV2.CenterButtonLabel(label);
        label.TextTrimming = TextTrimming.CharacterEllipsis;
        return label;
    }

    // One line of a two-line row on its own line box (8u), so the pair is centred in the row as a block.
    private static TextBlock LineText(string text, LayoutText type, Brush foreground)
    {
        var line = new TextBlock { Text = text, Foreground = foreground, FontFamily = LayoutV2.Inter };
        LayoutV2.TextLine(line, type);
        return line;
    }

    // The hint fades linearly from opaque to 0 at the panel's edge (ui-spec §2.2 Edge fade). The panel is one flat colour,
    // so its fill laid over the rows, opaque at the edge and clear at the whole rows, is that opacity mask exactly.
    private static LinearGradientBrush Fade(bool top)
    {
        var fill = new LinearGradientBrush { StartPoint = new Point(0, top ? 0 : 1), EndPoint = new Point(0, top ? 1 : 0) };
        fill.GradientStops.Add(new GradientStop { Offset = 0, Color = FillColor });
        fill.GradientStops.Add(new GradientStop { Offset = 1, Color = Color.FromArgb(0, FillColor.R, FillColor.G, FillColor.B) });
        return fill;
    }

    private bool FocusRow(Control target, FocusState state)
    {
        var index = target is Button button ? _buttons.IndexOf(button) : -1;
        if (index < 0) return false;
        _focusedRow = index;
        UpdateViewport(LayoutV2.Tokens);
        return target.Focus(state);
    }

    internal XamlFocusRouter.Binding RouterZone(string id) =>
        XamlFocusRouter.Controls(id, _buttons, remembered: _focusTarget, layout: Bale.Core.Browse.FocusZoneLayout.Vertical,
            focus: target => FocusRow(target, FocusState.Keyboard));

    internal void HandleNavigation(KeyRoutedEventArgs args)
    {
        if (RustShown) return;
        var step = SettingsInput.VerticalStep(args.Key);
        if (args.Key == VirtualKey.Tab)
            step = (Window.Current.CoreWindow.GetKeyState(VirtualKey.Shift) & CoreVirtualKeyStates.Down) != 0 ? -1 : 1;
        if (step != 0)
        {
            for (var next = _focusedRow + step; next >= 0 && next < _buttons.Count; next += step)
            {
                if (_buttons[next].IsEnabled && FocusRow(_buttons[next], FocusState.Keyboard)) break;
            }
            args.Handled = true;
        }
        else if (SettingsInput.HorizontalStep(args.Key) != 0)
        {
            args.Handled = true;
        }
    }

    private void OnRootGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            var target = RustShown ? (Control?)_rustHost : _focusTarget;
            if (!SettingsInput.IsWithin(args.NewFocusedElement, this) &&
                (target is null || !args.TrySetNewFocusedElement(target))) args.Cancel = true;
        }
        catch (Exception error)
        {
            Log.Error("Layout v2 menu focus", error);
        }
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        if (!SettingsInput.IsBack(args.Key))
        {
            if (RustShown) return;
            HandleNavigation(args);
            return;
        }
        _backPressed = true;
        args.Handled = true;
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs args)
    {
        if (!SettingsInput.IsBack(args.Key)) return;
        args.Handled = true;
        if (_backPressed) Dismissed?.Invoke();
    }

    private void OnScrimTapped(object sender, TappedRoutedEventArgs args)
    {
        if (!ReferenceEquals(args.OriginalSource, Scrim)) return;
        args.Handled = true;
        Dismissed?.Invoke();
    }
}
