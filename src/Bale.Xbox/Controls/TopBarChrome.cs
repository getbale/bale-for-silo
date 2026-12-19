using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>
/// The wordmark's text and style (ui-components B.4 Top bar), which RustBarJson measures for the shell's top bar and
/// the back bar. Both bars are drawn by native/bale-ui.
/// </summary>
internal static class TopBarChrome
{
    /// <summary>The wordmark's text (ui-components B.4 Top bar).</summary>
    internal const string WordmarkText = "BALE";

    /// <summary>The wordmark's text style: Inter bold at the body size, 2u of tracking.</summary>
    internal static void StyleWordmark(TextBlock wordmark)
    {
        var tokens = LayoutV2.Tokens;
        wordmark.FontFamily = LayoutV2.Inter;
        wordmark.FontSize = tokens.Body.Size;
        wordmark.FontWeight = FontWeights.Bold;
        wordmark.Foreground = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TopBarWordmark));
        // The render uses 2u of tracking. XAML measures this as thousandths of an em.
        wordmark.CharacterSpacing = (int)Math.Round(1000 * (tokens.GapSmall / 2) / wordmark.FontSize);
    }
}
