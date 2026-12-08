using Bale.Core.Native;

namespace Bale.Core.Layout;

public readonly record struct AzColumnRow(double Top, LayoutText Text);

/// <summary>The gapless, vertically centred magnified column from UI spec B.2.3.</summary>
public static class AzColumnLayout
{
    public const int EntryCount = 28;

    public static AzColumnRow[] Rows(LayoutTokens tokens, int highlight) =>
        BaleCoreLayout.AzColumnRows(tokens, highlight);
}
