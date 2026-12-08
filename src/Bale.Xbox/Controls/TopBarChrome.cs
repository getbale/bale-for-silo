using Bale.Core.Layout;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

internal class TopBarChrome
{
    private readonly LayoutTokens _tokens = LayoutV2.Tokens;
    private readonly ButtonBase _tab;
    private readonly PillRowMotion _row;
    private readonly PillMotion _pill;
    private readonly SolidColorBrush? _mark;
    private readonly Viewbox _icon;
    private readonly TextBlock _label;
    private readonly double _labelWidth;
    private TopBarTabState? _state;

    internal TopBarChrome(ButtonBase tab, PillRowMotion row, string title, string path, SolidColorBrush? mark = null)
    {
        _tab = tab;
        _row = row;
        _mark = mark;
        tab.Height = _tokens.TopBarHeight;
        _pill = new PillMotion(tab, _tokens.TopBarHeight, _tokens.TabRadius, _tokens.TopBarCursor,
            _tokens.TopBarCursor / 2, LayoutV2.FromArgb(LayoutColors.TopBarCursor), hasMark: mark is not null);
        _pill.SetFill(new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarPill)));
        _icon = LucideIcon.Create(path, _tokens.TopBarIconSize);
        ArtworkTextShadow.Attach(_icon);
        double inset = TopBarLayout.IconInset(_tokens);
        _pill.AddInk(_icon, inset, inset);

        _label = new TextBlock
        {
            Text = title,
            FontFamily = LayoutV2.Inter,
            FontSize = _tokens.Body.Size,
            FontWeight = FontWeights.Normal,
            Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarLabel)),
        };
        _label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        _labelWidth = _label.DesiredSize.Width;
        double left = TopBarLayout.LabelLeft(_tokens);
        _pill.AddInk(_label, left, (_tokens.TopBarHeight - _label.DesiredSize.Height) / 2);
        _pill.ClipLabel(_label, left, _tokens.TopBarLabelEndPadding);
    }

    public void Update(TopBarTabState state, bool animate)
    {
        if (_tab is ToggleButton toggle) toggle.IsChecked = state.Current;
        if (_mark is not null) _pill.SetMarkColor(state.Current ? _mark.Color : Windows.UI.Colors.Transparent);
        if (_state == state) return;
        animate &= _state is not null;
        if (_state?.PillOpacity != state.PillOpacity)
            _pill.FadeFill(state.PillOpacity, animate);
        if (_state?.IconOpacity != state.IconOpacity)
            PillMotion.FadeInk(_icon, state.IconOpacity, animate, LayoutTokens.TopBarFadeMilliseconds);
        if (_state?.Expanded != state.Expanded)
        {
            _row.Resize(_pill, TopBarLayout.Width(_tokens, state.Expanded, _labelWidth), animate);
            _pill.ShowCursor(state.Expanded, animate);
            PillMotion.FadeInk(_label, state.Expanded ? 1 : 0, animate);
            var mark = TopBarLayout.Mark(_tokens, state.Expanded, _labelWidth);
            _pill.MoveMark(mark.X, mark.Y, mark.Width, _tokens.TopBarMarkHeight, animate);
        }
        _state = state;
    }

    internal static void ConfigureWordmark(TextBlock wordmark, Border shadow)
    {
        var tokens = LayoutV2.Tokens;
        wordmark.FontFamily = LayoutV2.Inter;
        wordmark.FontSize = tokens.Body.Size;
        wordmark.FontWeight = FontWeights.Bold;
        wordmark.Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarWordmark));
        // The render uses 2u of tracking. XAML measures this as thousandths of an em.
        wordmark.CharacterSpacing = (int)Math.Round(1000 * (tokens.GapSmall / 2) / wordmark.FontSize);
        UiShadow.Attach(shadow, wordmark, new UiShadow.Settings(
            LayoutV2.FromArgb(LayoutColors.TopBarWordmarkShadow), (float)LayoutColors.TopBarWordmarkShadowOpacity,
            (float)tokens.TopBarWordmarkShadowBlur, OffsetY: 0));
    }
}
