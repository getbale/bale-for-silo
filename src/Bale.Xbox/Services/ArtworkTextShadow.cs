using Bale.Core.Layout;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Path = Windows.UI.Xaml.Shapes.Path;

namespace Bale.Xbox.Services;

/// <summary>
/// ui-tokens.md "Text on artwork shadow" (owner 12-08): every text and icon drawn straight on artwork or video, with
/// no surface of its own, gets a soft shadow (black 25 %, 0.5u down, 1.5u blur) plus a tight contact shadow (black
/// 17.5 %, 0.5u blur). Never on surfaces (Settings, dialogs, menus, panels, pills, buttons); the hero title, wordmark,
/// card badges and subtitles keep their own stronger rules.
/// </summary>
/// <remarks>
/// UiShadow draws at its host's origin, under the host's own children, and only a Shape or TextBlock can be the mask
/// (a Border mask throws). So the host is an empty element laid out exactly where the text or path is, placed before
/// it. Each attached element registers two shadows with UiResidency (one per layer).
/// </remarks>
internal static class ArtworkTextShadow
{
    internal static UiShadow.Settings[] Layers(LayoutTokens tokens, double scale = 1)
    {
        var color = LayoutV2.FromArgb(LayoutColors.ArtworkTextShadow);
        return
        [
            new(color, (float)LayoutColors.ArtworkTextShadowOpacity, (float)(tokens.ArtworkTextShadowBlur * scale),
                (float)(tokens.ArtworkTextShadowOffsetY * scale)),
            new(color, (float)LayoutColors.ArtworkTextShadowContactOpacity, (float)(tokens.ArtworkTextShadowContactBlur * scale), 0),
        ];
    }

    /// <summary>Shadows a text in a Grid (a sibling host in the same cell), or in another panel or a Border (wrapped in a Grid).</summary>
    internal static void Attach(TextBlock text)
    {
        try
        {
            var host = new Grid { IsHitTestVisible = false };
            // In a wrapper Grid of its own the host stretches with the text; a fixed width copied from the text would
            // hold the wrapper (and the stretched text) at its widest ever, so a shorter line kept the old width.
            bool wrapped = true;
            if (text.Parent is Border border)
            {
                // A Border holds one child: the text moves into a Grid with its host.
                border.Child = null;
                border.Child = new Grid { Children = { host, text } };
            }
            else if (text.Parent is not Panel parent)
            {
                return;
            }
            else if (parent is Grid grid)
            {
                wrapped = false;
                Grid.SetRow(host, Grid.GetRow(text));
                Grid.SetColumn(host, Grid.GetColumn(text));
                Grid.SetRowSpan(host, Grid.GetRowSpan(text));
                Grid.SetColumnSpan(host, Grid.GetColumnSpan(text));
                grid.Children.Insert(grid.Children.IndexOf(text), host);
            }
            else
            {
                // A StackPanel or Canvas would give a sibling its own slot, so the text moves into a Grid of its own
                // that takes the text's slot; its margin and alignment stay on the text.
                int index = parent.Children.IndexOf(text);
                var wrapper = new Grid
                {
                    HorizontalAlignment = text.HorizontalAlignment,
                    VerticalAlignment = text.VerticalAlignment,
                };
                Canvas.SetLeft(wrapper, Canvas.GetLeft(text));
                Canvas.SetTop(wrapper, Canvas.GetTop(text));
                parent.Children.RemoveAt(index);
                wrapper.Children.Add(host);
                wrapper.Children.Add(text);
                parent.Children.Insert(index, wrapper);
            }
            Follow(host, text, sizeFromText: !wrapped);
            UiShadow.Attach(host, text, Layers(LayoutV2.Tokens));
        }
        catch (Exception ex)
        {
            Log.Error("Artwork text shadow", ex);
        }
    }

    /// <summary>
    /// Shadows a LucideIcon (a Viewbox around one 24-unit Path). The host sits inside the Viewbox with the path, so
    /// the Viewbox scales both; the blur and offset are divided by that scale to keep their token sizes on screen.
    /// </summary>
    internal static void Attach(Viewbox icon)
    {
        try
        {
            if (icon.Child is not Path path || double.IsNaN(icon.Width) || icon.Width <= 0) return;
            var host = new Grid { IsHitTestVisible = false, Width = path.Width, Height = path.Height };
            icon.Child = null;
            icon.Child = new Grid { Children = { host, path } };
            UiShadow.Attach(host, path, Layers(LayoutV2.Tokens, path.Width / icon.Width));
        }
        catch (Exception ex)
        {
            Log.Error("Artwork icon shadow", ex);
        }
    }

    private static void Follow(FrameworkElement host, TextBlock text, bool sizeFromText)
    {
        void Sync()
        {
            host.Margin = text.Margin;
            host.HorizontalAlignment = text.HorizontalAlignment;
            host.VerticalAlignment = text.VerticalAlignment;
            if (sizeFromText)
            {
                host.Width = text.ActualWidth;
                host.Height = text.ActualHeight;
            }
            host.Opacity = text.Opacity;
            host.Visibility = text.Visibility;
        }
        Sync();
        text.SizeChanged += (_, _) => Sync();
        text.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => Sync());
        text.RegisterPropertyChangedCallback(UIElement.OpacityProperty, (_, _) => Sync());
        text.RegisterPropertyChangedCallback(FrameworkElement.MarginProperty, (_, _) => Sync());
    }
}
