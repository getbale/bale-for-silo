using Bale.Core.Layout;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

internal static class LoadingSkeleton
{
    private static LayoutTokens Tokens => LayoutV2.Tokens;

    public static void Show(Canvas host, bool show, Action<Canvas> populate)
    {
        if (!show)
        {
            host.Visibility = Visibility.Collapsed;
            host.Children.Clear();
            return;
        }
        if (host.Children.Count == 0) populate(host);
        host.Visibility = Visibility.Visible;
    }

    public static void Grid(Canvas cards, Canvas title, bool show, RailSlotLayout slots)
    {
        var tokens = Tokens;
        Show(cards, show, host => Rows(host, slots, tokens.GridFirstArtTop, tokens.GridRowPitch, tokens.PosterRadius));
        Show(title, show, host => Title(host, tokens.GridTitleLine.Top));
    }

    public static void Shape(Canvas host, double x, double y, double width, double height, double radius)
    {
        if (width <= 0 || height <= 0) return;
        var tile = new SkeletonPlaceholder { Width = width, Height = height, Radius = radius };
        Canvas.SetLeft(tile, x);
        Canvas.SetTop(tile, y);
        host.Children.Add(tile);
    }

    public static void Line(Canvas host, double x, double y, double width, LayoutText line)
    {
        double height = Math.Min(Tokens.Body.Size, line.LineHeight);
        Shape(host, x, y + (line.LineHeight - height) / 2, width, height, height / 2);
    }

    public static void Info(Canvas host, bool actions)
    {
        var t = Tokens;
        var box = t.InfoBox;
        var x = t.ContentLeft;
        var logoHeight = t.Snap(box.Logo.Height * 0.55);
        Shape(host, x, box.Logo.Bottom - logoHeight, t.Snap(t.LogoMaxWidth * 0.7), logoHeight, t.PosterRadius);
        Line(host, x, box.Metadata.Top, t.Snap(t.LogoMaxWidth * 0.45), t.Body);
        for (int i = 0; i < LayoutTokens.SynopsisLines; i++)
            Line(host, x, box.Synopsis.Top + i * t.Body.LineHeight,
                i == LayoutTokens.SynopsisLines - 1 ? t.Snap(box.SynopsisWidth * 0.6) : box.SynopsisWidth, t.Body);
        Line(host, x, box.Details.Top, t.Snap(t.LogoMaxWidth * 0.55), t.Body);

        if (!actions) return;
        double play = 56 * t.Unit;
        Shape(host, x, box.Buttons.Top, play, t.ButtonHeight, t.ButtonRadius);
        x += play + t.GapSmall;
        for (int i = 0; i < 4; i++, x += t.ButtonHeight + t.GapSmall)
            Shape(host, x, box.Buttons.Top, t.ButtonHeight, t.ButtonHeight, t.ButtonRadius);
    }

    public static void Heading(Canvas host, double y) =>
        Line(host, Tokens.ContentLeft, y, 64 * Tokens.Unit, Tokens.Heading);

    public static void Title(Canvas host, double y) =>
        Line(host, Tokens.ContentLeft, y, 60 * Tokens.Unit, Tokens.PageTitle);

    public static void Rows(Canvas host, RailSlotLayout slots, double top, double pitch, double radius,
        double? left = null, double? bottom = null)
    {
        double end = bottom ?? Tokens.SafeBottom;
        for (double y = top; y < end; y += pitch)
            Row(host, slots, y, radius, left);
    }

    public static void Row(Canvas host, RailSlotLayout slots, double y, double radius, double? left = null)
    {
        for (int i = 0; i < slots.VisibleSlots; i++)
            Shape(host, (left ?? slots.SideInset) + i * (slots.CardWidth + slots.Gap), y,
                slots.CardWidth, slots.CardHeight, radius);
    }

    public static void Cast(Canvas host)
    {
        var t = Tokens;
        var slots = t.Cast;
        double top = t.FirstRowLine + t.Heading.LineHeight + t.GapMedium;
        Line(host, t.ContentLeft, t.FirstRowLine, 56 * t.Unit, t.Heading);
        foreach (double x in slots.LeftPositions)
        {
            Shape(host, x + slots.ArtworkLeftOffset, top, slots.Height, slots.Height, slots.Height / 2);
            Line(host, x + slots.Width * 0.2, top + slots.Height + t.GapSmall, slots.Width * 0.6, t.Body);
        }
    }
}
