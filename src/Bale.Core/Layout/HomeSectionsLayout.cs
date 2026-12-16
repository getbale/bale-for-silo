namespace Bale.Core.Layout;

/// <summary>
/// Customize Home (ui-pages.md B.2 item 8, Home sections; generator ui-layout-pages.py home_editor/home_card): every size
/// derives from the tokens. The title and pills sit on the grid pages' title line, the first card on their first art
/// line; a card is 1.5 button heights with three 16:9 thumbnails one small gap inside its height; the hint sits on the
/// bottom line, and the list ends one medium gap above it.
/// </summary>
public sealed record HomeSectionsLayout(LayoutTokens Tokens)
{
    public double TitleTop => Tokens.GridTitleLine.Top;
    public double PillsTop => TitleTop + (Tokens.PageTitle.LineHeight - Tokens.TabHeight) / 2;
    public double ListTop => Tokens.GridFirstArtTop;
    public double CardHeight => Tokens.Snap(1.5 * Tokens.ButtonHeight);
    public double CardGap => Tokens.GapSmall;
    public double CardPadding => 8 * Tokens.Unit;
    public double CardRadius => Tokens.ButtonHeight / 2;
    public double IconSize => Tokens.TopBarIconSize;
    public double ThumbHeight => CardHeight - 2 * Tokens.GapSmall;
    public double ThumbWidth => Tokens.Snap(ThumbHeight * 16 / 9);
    public double ThumbRadius => Tokens.CardRadius / 2;
    public double BadgePadding => 3 * Tokens.Unit;
    public double BadgeRadius => 3 * Tokens.Unit;
    public double HiddenHeadingInset => 8 * Tokens.Unit;
    public double HintTop => Tokens.SafeBottom - Tokens.Caption.LineHeight;
    public double ListBottom => HintTop - Tokens.GapMedium;
    public double OptionsWidth => 120 * Tokens.Unit;
    public double OptionsPadding => Tokens.GapSmall;
    public double OptionsRadius => Tokens.PanelRadius;
    public double HiddenOpacity => 0.42;

    public OverlayMenuLayout Panel(double top, double width, IReadOnlyList<double> rows)
    {
        // The shared menu fit uses menu padding and a safe-top origin. Translate the list band to that origin
        // and account for the Home panel's smaller padding before fitting its whole rows and half-row hint.
        var paddingDifference = 2 * (Tokens.MenuPanelPadding - OptionsPadding);
        var fit = OverlayMenuLayout.ForDetail(Tokens, Tokens.SafeTop + ListBottom - ListTop + paddingDifference,
            rows, hasHeader: false);
        if (fit.IsCapped)
            fit = OverlayMenuLayout.ForDetail(Tokens, Tokens.SafeTop + ListBottom - ListTop + paddingDifference,
                rows, hasHeader: true);
        var height = fit.Height - paddingDifference;
        return fit with
        {
            Left = Tokens.ContentRight - width,
            Top = Math.Clamp(Tokens.Snap(top), ListTop, ListBottom - height),
            Width = width,
            Height = height,
        };
    }

    public static HomeSectionsLayout Xbox { get; } = new(LayoutTokens.Xbox);
}
