namespace Bale.Core.Layout;

/// <summary>
/// Who's watching, the profile editor, the picture picker, Change account and the PIN pad (ui-pages.md B.2 item 10;
/// generator ui-layout-profiles.py). The editor's two parts are the sign-in pages' (<see cref="SignInLayout"/>).
/// </summary>
public sealed record ProfilesLayout(LayoutTokens Tokens)
{
    public const int PickerColumns = 6;
    public const double LockStroke = 2.4;
    public const double AddStroke = 1.8;
    public const double CheckStroke = 3;

    private double U => Tokens.Unit;

    // Who's watching
    public double PictureSize => 56 * U;
    public double TileWidth => PictureSize + Tokens.GapLarge;
    public double LockSize => 5.5 * U;
    public double LockGap => 2.5 * U;
    public double AddIconSize => 16 * U;
    public double BadgeSize => 15 * U;
    public double BadgeIconSize => 7 * U;
    /// <summary>Where the tiles start below the block's top.</summary>
    public double PickerTilesTop => Tokens.PageTitle.LineHeight + Tokens.GapSmall + Tokens.Body.LineHeight + 2 * Tokens.GapLarge;
    public double TileHeight => PictureSize + Tokens.GapMedium + Tokens.Body.LineHeight;
    public double PickerBlockHeight => PickerTilesTop + TileHeight + Tokens.Caption.LineHeight;
    /// <summary>The bottom of the space the block is centred in; the buttons start M below it.</summary>
    public double PickerBottom => Tokens.SafeBottom - Tokens.ButtonHeight - Tokens.GapMedium;
    public double PickerTop => (Tokens.TopBarBottom + PickerBottom - PickerBlockHeight) / 2;

    // New / Edit profile
    public double EditorPictureSize => 70 * U;
    public double DescriptionWidth => SignInLayout.Xbox.ColumnWidth + 30 * U;
    public double EditorColumnHeight => Tokens.PageTitle.LineHeight + Tokens.GapLarge + Tokens.ButtonHeight
        + 4 * (Tokens.GapSmall + Tokens.ButtonHeight) + Tokens.GapLarge + Tokens.ButtonHeight;

    // Choose a picture
    public const int PictureColumns = 6;
    public const int PictureRows = 3;
    public double PicturePillsTop => Tokens.SearchHeaderTop + Tokens.PageTitle.LineHeight + Tokens.GapMedium;
    public double PictureGridTop => PicturePillsTop + Tokens.TabHeight + Tokens.GapMedium + 2 * U;
    public double PictureGridPitch => (Tokens.SafeBottom - PictureGridTop - GridPictureSize) / (PictureRows - 1);
    public double GridPictureSize => Tokens.Poster.Width;
    public double PictureGridRight => Tokens.Poster.LeftPositions[PictureColumns - 1] + GridPictureSize;
    public double PreviewLeft => Tokens.Poster.LeftPositions[PictureColumns];
    public double PreviewWidth => Tokens.ContentRight - PreviewLeft;
    public double PreviewSize => 80 * U;
    public double PictureCheckSize => 12 * U;
    public double ShuffleIconSize => 6 * U;
    public double ShuffleGap => 3 * U;

    // Change account
    public double AccountsTop => Tokens.SearchHeaderTop + Tokens.PageTitle.LineHeight + Tokens.GapLarge;
    public double AccountsLeft => Tokens.ContentLeft + Tokens.SettingsCategoryWidth + Tokens.GapLarge;
    public double AccountRowHeight => Tokens.MenuDetailRowHeight + 2 * U;
    public double AccountRowPaddingLeft => 6 * U;
    public double AccountRowPaddingRight => Tokens.GapMedium + 2 * U;
    public double AccountRowGap => Tokens.GapMedium - 2 * U;

    // PIN pad
    public double PinKeyGap => Tokens.GapSmall + 2 * U;
    public double PinPanelWidth => 3 * Tokens.ButtonHeight + 2 * PinKeyGap + 4 * Tokens.GapLarge;
    public double PinPictureSize => 28 * U;
    public double PinDotSize => 6 * U;
    public double PinDotGap => 7 * U;
    public double PinDotStroke => 0.75 * U;

    public static ProfilesLayout Xbox { get; } = new(LayoutTokens.Xbox);
}
