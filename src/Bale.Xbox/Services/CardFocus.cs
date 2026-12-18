using System.Numerics;
using Bale.Xbox.Controls;
using Bale.Xbox.Views;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Services;

/// <summary>
/// Card focus as Silo's Apple TV app draws it (TVCardFocusStyle.swift:5,62-71,105-129,181-215):
/// the art lifts 1.05 with a 2 epx white outline at 70% and a dark drop shadow, while the caption
/// underneath brightens from 45%/32% to 100%/92% with a soft white glow and drops clear of the grown art.
/// Takes the container as a ContentControl: under Native AOT, focus events report list containers
/// as their ContentControl base, so `is ListViewItem` never matches.
/// </summary>
internal static class CardFocus
{
    public const float ArtScale = CardRailMetrics.ArtScale;
    public const double UnfocusedTitleOpacity = 0.45;
    public const double UnfocusedSubtitleOpacity = 0.32;
    public const double FocusedTitleOpacity = 1.0;
    public const double FocusedSubtitleOpacity = 0.92;

    private static readonly TimeSpan Duration = TimeSpan.FromMilliseconds(120);
    // TVCardFocusStyle.swift:123-124: two soft white glow layers behind focused caption text.
    private static readonly UiShadow.Settings[] CaptionGlowSettings =
    [
        new(Colors.White, 0.22f, 8, 0),
        new(Colors.White, 0.12f, 3, 0),
    ];
    private static ContentControl? _retained;

    // TvMediaCardContextMenu owns input in a separate popup without unfocusing the underlying card.
    // Retain its existing visuals, including page-specific scale/ring treatment, not actual focus.
    public static bool IsRetained(ContentControl item) => ReferenceEquals(_retained, item);
    public static void Retain(ContentControl item)
    {
        CardCaptionScroll.Stop(item);
        _retained = item;
    }

    public static void Release(ContentControl item, bool clearVisuals)
    {
        if (!IsRetained(item)) return;
        _retained = null;
        if (!clearVisuals) return;
        Apply(item, false);
    }

    internal static void ApplyRingOnly(ContentControl item, bool focused)
    {
        if (item.ContentTemplateRoot is not FrameworkElement root) return;
        CardCaptionScroll.FocusChanged(item, root, focused);
        if (!focused && IsRetained(item)) return;
        SetOpacity(root, "FocusRing", focused ? 1 : 0);
        SetOpacity(root, "EpisodeFocusRing", focused ? 1 : 0);
    }

    public static void Apply(ContentControl item, bool focused, float artScale = ArtScale, double? horizontalGlowOutset = null)
    {
        if (item.ContentTemplateRoot is not FrameworkElement root) return;
        CardCaptionScroll.FocusChanged(item, root, focused);
        if (!focused && IsRetained(item)) return;

        SetOpacity(root, "FocusRing", focused ? 1 : 0);
        SetOpacity(root, "EpisodeFocusRing", focused ? 1 : 0);
        if (root.FindName("FocusGlow") is FrameworkElement glow)
        {
            if (horizontalGlowOutset is { } outset)
            {
                var margin = glow.Margin;
                if (margin.Left != -outset || margin.Right != -outset)
                    glow.Margin = new Thickness(-outset, margin.Top, -outset, margin.Bottom);
            }

            glow.Opacity = focused ? 1 : 0;
        }
        // Legacy overlay caption fallback (if any template still uses FocusCaption).
        SetOpacity(root, "FocusCaption", focused ? 1 : 0);

        double artHeight = 0;
        if (root.FindName("Art") is FrameworkElement art)
        {
            artHeight = art.ActualHeight > 0 ? art.ActualHeight : art.Height;
            art.ScaleTransition ??= new Vector3Transition { Duration = Duration };
            art.CenterPoint = new Vector3((float)art.ActualWidth / 2, (float)art.ActualHeight / 2, 0);
            var scale = focused ? artScale : 1f;
            art.Scale = new Vector3(scale, scale, 1);
        }

        ApplyCaption(root, focused, artHeight, artScale);
    }

    private static void ApplyCaption(FrameworkElement root, bool focused, double artHeight, float artScale)
    {
        if (root.FindName("CaptionTitle") is TextBlock title)
        {
            title.OpacityTransition ??= new ScalarTransition { Duration = Duration };
            title.Opacity = focused ? FocusedTitleOpacity : UnfocusedTitleOpacity;
            if (root.FindName("CaptionTitleGlow") is FrameworkElement titleGlow)
            {
                if (focused) UiShadow.Attach(titleGlow, title, CaptionGlowSettings);
                else UiShadow.Detach(titleGlow);
            }
        }

        if (root.FindName("CaptionSubtitle") is TextBlock subtitle)
        {
            subtitle.OpacityTransition ??= new ScalarTransition { Duration = Duration };
            subtitle.Opacity = focused ? FocusedSubtitleOpacity : UnfocusedSubtitleOpacity;
            if (root.FindName("CaptionSubtitleGlow") is FrameworkElement subtitleGlow)
            {
                if (focused && subtitle.Visibility == Visibility.Visible
                    && subtitle.Parent is not UIElement { Visibility: Visibility.Collapsed })
                    UiShadow.Attach(subtitleGlow, subtitle, CaptionGlowSettings);
                else
                    UiShadow.Detach(subtitleGlow);
            }
        }

        if (root.FindName("CaptionBlock") is FrameworkElement caption)
        {
            var spacing = root is StackPanel stack ? stack.Spacing
                : root is UserControl { Content: StackPanel inner } ? inner.Spacing : 0;
            var drop = focused ? CardRailMetrics.CaptionFocusDrop(artHeight, artScale, spacing) : 0;
            caption.TranslationTransition ??= new Vector3Transition { Duration = Duration };
            caption.Translation = new Vector3(0, (float)drop, 0);
        }
    }

    private static void SetOpacity(FrameworkElement root, string name, double opacity)
    {
        if (root.FindName(name) is UIElement element)
        {
            element.Opacity = opacity;
        }
    }
}
