using System.Globalization;
using Bale.Core.Layout;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Markup;

namespace Bale.Xbox.Views;

internal static class LucideIcon
{
    internal static Viewbox Create(string pathData, double size, double stroke = TopBarLayout.GlyphStroke,
        string ink = "White", bool filled = false)
    {
        // UWP's XAML Path parser understands SVG path commands. Give the Viewbox
        // the entire Lucide grid so differing glyph bounds never affect alignment.
        string path = string.Create(CultureInfo.InvariantCulture, $"""
            <Path xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
                  Width="{TopBarLayout.GlyphGrid}" Height="{TopBarLayout.GlyphGrid}" Stretch="None"
                  Fill="{(filled ? ink : "Transparent")}" Stroke="{ink}" StrokeThickness="{stroke}" StrokeLineJoin="Round"
                  StrokeStartLineCap="Round" StrokeEndLineCap="Round" Data="{pathData}" />
            """);
        return new Viewbox { Width = size, Height = size, Child = (UIElement)XamlReader.Load(path) };
    }
}
