using Bale.Core.Browse;
using Bale.Core.Native;

namespace Bale.Core.Layout;

/// <summary>Top-bar destinations in visual and directional order (B.7, TB-8).</summary>
public enum TopBarTab
{
    Search,
    Home,
    Movies,
    Series,
    Music,
    Audiobooks,
    Mixed,
    ForYou,
    Calendar,
}

public readonly record struct TopBarTabState(bool Current, bool Expanded, double PillOpacity, double IconOpacity)
{
    public static TopBarTabState Resolve(TopBarTab tab, TopBarTab? current, TopBarTab? focused, bool barFocused) =>
        BaleCoreLayout.TopBarTabStateResolve(tab, current, focused, barFocused);
}

public readonly record struct TopBarMark(double X, double Y, double Width, double Height);

public static class TopBarLayout
{
    public const int GlyphGrid = 24;
    public const int GlyphStroke = 2;
    public const int FocusMilliseconds = 120; // TM-1

    public static TopBarTab Destination(string? page, LibraryTabType? library) =>
        BaleCoreLayout.TopBarDestination(page, library);

    public static double IconInset(LayoutTokens tokens) => BaleCoreLayout.TopBarIconInset(tokens);
    public static double LabelLeft(LayoutTokens tokens) => BaleCoreLayout.TopBarLabelLeft(tokens);

    public static double Width(LayoutTokens tokens, bool expanded, double labelWidth) =>
        BaleCoreLayout.TopBarWidth(tokens, expanded, labelWidth);

    // B.4 uses the same ink bounds for all the Lucide tabs. Center the mark in the
    // remaining space below the nominal icon ink or the centered Inter label's baseline.
    public static TopBarMark Mark(LayoutTokens tokens, bool expanded, double labelWidth) =>
        BaleCoreLayout.TopBarMark(tokens, expanded, labelWidth);
}
