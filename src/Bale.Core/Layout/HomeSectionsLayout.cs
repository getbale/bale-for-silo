namespace Bale.Core.Layout;

/// <summary>
/// Where the options of a row of Customize Home open (ui-pages.md B.2 item 8, Home sections; generator ui-layout-pages.py
/// home_editor): at the content's right edge, beside the row, inside the list's band. Rust draws the page itself.
/// </summary>
public sealed record HomeSectionsLayout(LayoutTokens Tokens)
{
    public double ListTop => Tokens.GridFirstArtTop;
    public double ListBottom => Tokens.SafeBottom - Tokens.Caption.LineHeight - Tokens.GapMedium;
    public double OptionsWidth => 120 * Tokens.Unit;
    public double OptionsPadding => Tokens.GapSmall;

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
