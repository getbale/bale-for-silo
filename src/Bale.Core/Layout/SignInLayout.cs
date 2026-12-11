namespace Bale.Core.Layout;

/// <summary>
/// The sign-in pages (ui-pages.md B.2 item 9; generator ui-layout-signin.py): a column of copy over the first four
/// poster slots and one card, the same box on every page, over the last three.
/// </summary>
public sealed record SignInLayout(LayoutTokens Tokens)
{
    public double ColumnWidth => Slots(4);
    public double CardWidth => Slots(3);
    public double CardLeft => Tokens.ContentRight - CardWidth;
    public double CardHeight => 174 * Tokens.Unit;
    public double QrSize => 78 * Tokens.Unit;
    public double QrPadding => 7 * Tokens.Unit;
    public double QrRadius => 6 * Tokens.Unit;
    public double CodeTracking => 1.5 * Tokens.Unit;
    public double CardIconSize => 20 * Tokens.Unit;
    public double IconSize => 7 * Tokens.Unit;
    /// <summary>Where a field's text starts: its padding, its icon and the gap after it.</summary>
    public double FieldTextLeft => Tokens.GapMedium + IconSize + Tokens.GapSmall;
    public double PasswordWidth => ColumnWidth - Tokens.GapSmall - Tokens.ButtonHeight;
    public double PortWidth => Slots(2);

    public static SignInLayout Xbox { get; } = new(LayoutTokens.Xbox);

    private double Slots(int count) => (count - 1) * Tokens.Poster.Pitch + Tokens.Poster.Width;
}
