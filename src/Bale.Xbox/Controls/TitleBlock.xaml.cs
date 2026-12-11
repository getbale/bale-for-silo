using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>Title art, facts, synopsis and credits shared by landing and Detail.</summary>
public sealed partial class TitleBlock : UserControl
{
    private TextBlock? _v2Synopsis;
    private readonly RatingBox?[] _ratingBoxes = new RatingBox?[RatingBoxes.MaxShown];

    public TitleBlock() => InitializeComponent();

    internal Grid TitleContainer => TitleSlot;
    internal TextBlock Credit => CreditLine;
    internal StackPanel HeadingGroup => TextTitle;
    internal Image Logo => TitleLogo;
    internal TextBlock Overview => _v2Synopsis ?? Synopsis;
    internal Button OverviewButton => SynopsisButton;

    internal void UseLayoutV2(LayoutTokens tokens)
    {
        var info = tokens.InfoBox;
        Width = tokens.ContentWidth;
        TitleSlot.Height = info.Logo.Height;
        TitleSlot.MaxWidth = tokens.LogoMaxWidth;
        TitleLogo.MaxHeight = info.Logo.Height;
        TitleLogo.MaxWidth = tokens.LogoMaxWidth;
        LayoutV2.TextLine(TitleText, tokens.PageTitle);
        TitleText.Height = double.NaN;
        TitleText.TextWrapping = TextWrapping.Wrap;
        TitleText.MaxLines = 2;
        LayoutV2.TextLine(SubtitleText, tokens.Heading);
        TextTitle.Spacing = 0;

        MetadataRow.Margin = TopGap(info.Metadata.Top - info.Logo.Bottom);
        MetadataRow.Height = info.Metadata.Height;
        LayoutV2.TextLine(MetadataTail, tokens.Body);
        LayoutV2.TextLine(RatingSeparator1, tokens.Body);
        LayoutV2.TextLine(RatingSeparator2, tokens.Body);
        RatingSeparator1.TextTrimming = RatingSeparator2.TextTrimming = TextTrimming.None;

        SynopsisButton.Margin = TopGap(info.Synopsis.Top - info.Metadata.Bottom);
        _v2Synopsis = LayoutV2.ConfigureSynopsisButton(SynopsisButton, V2ButtonTemplateSource.Template, Synopsis.Foreground);

        CreditLine.Margin = TopGap(info.Details.Top - info.Synopsis.Bottom);
        LayoutV2.TextLine(CreditLine, tokens.Body);
    }

    private static Thickness TopGap(double gap) => new(0, gap, 0, 0);

    internal void SetOverview(string? overview)
    {
        var text = Overview;
        if (text.Text != (overview ?? string.Empty)) text.Text = overview ?? string.Empty;
    }

    internal void SetCredit(string? credit)
    {
        if (CreditLine.Text != (credit ?? string.Empty)) CreditLine.Text = credit ?? string.Empty;
    }

    internal void SetMetadata(HeroMetadata? metadata)
    {
        MetadataTail.MaxWidth = double.PositiveInfinity;
        MetadataTail.Text = LayoutV2Editorial.Metadata(metadata);
        var boxes = LayoutV2Editorial.RatingBoxes(metadata);
        var tokens = LayoutV2.Tokens;
        var boxWidths = new double[_ratingBoxes.Length];
        for (int i = 0; i < _ratingBoxes.Length; i++)
        {
            var (separator, slot) = i == 0 ? (RatingSeparator1, RatingSlot1) : (RatingSeparator2, RatingSlot2);
            var box = i < boxes.Count ? boxes[i] : null;
            if (_ratingBoxes[i] != box)
            {
                _ratingBoxes[i] = box;
                slot.Child = box is null ? null : RatingBoxView.Create(box, tokens);
            }
            slot.Visibility = box is null ? Visibility.Collapsed : Visibility.Visible;
            // The boxes replace the old "★ 7.9" part, so the line's own separator stays between the parts.
            separator.Visibility = box is not null && (i > 0 || MetadataTail.Text.Length > 0) ? Visibility.Visible : Visibility.Collapsed;
            foreach (FrameworkElement part in new FrameworkElement[] { separator, slot })
            {
                if (part.Visibility != Visibility.Visible) continue;
                part.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                boxWidths[i] += part.DesiredSize.Width;
            }
        }
        // The boxes never truncate; the text before them gives way (ellipsis) when the line is full.
        double row = double.IsNaN(Width) ? ActualWidth : Width;
        if (row <= 0) return;
        var (genres, shown) = LayoutV2Editorial.FitMetadata(Math.Max(0, (metadata?.Trailing.Count ?? 0) - 1), boxes.Count, row,
            count =>
            {
                MetadataTail.Text = LayoutV2Editorial.Metadata(metadata, count);
                MetadataTail.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                return MetadataTail.DesiredSize.Width;
            },
            count => boxWidths.Take(count).Sum());
        MetadataTail.Text = LayoutV2Editorial.Metadata(metadata, genres);
        if (shown < boxes.Count)
            RatingSeparator2.Visibility = RatingSlot2.Visibility = Visibility.Collapsed;
        MetadataTail.MaxWidth = Math.Max(0, row - boxWidths.Take(shown).Sum());
    }

    /// <summary>
    /// Text on artwork shadow (owner 12-08): the metadata, synopsis and details lines sit straight on the backdrop.
    /// The title keeps its own stronger shadow (AttachTitleShadows); the rating boxes are surfaces.
    /// </summary>
    internal void AttachArtworkTextShadows()
    {
        foreach (var text in new[] { MetadataTail, RatingSeparator1, RatingSeparator2, Overview, CreditLine })
            ArtworkTextShadow.Attach(text);
    }

    internal void SetTitle(string title, string? episodeTitle = null)
    {
        // Only changed text is set, so a hero handed from landing to Detail keeps its title steady.
        var (heading, subtitle) = DetailTitle.Split(title);
        var headingText = heading.ToUpperInvariant();
        if (TitleText.Text != headingText) TitleText.Text = headingText;
        if (episodeTitle is not null)
        {
            if (SubtitleText.Text != episodeTitle) SubtitleText.Text = episodeTitle;
            SubtitleText.Foreground = new SolidColorBrush(Color.FromArgb(0xF0, 0xFF, 0xFF, 0xFF));
            SubtitleText.CharacterSpacing = 0;
        }
        else
        {
            var subtitleText = subtitle?.ToUpperInvariant() ?? string.Empty;
            if (SubtitleText.Text != subtitleText) SubtitleText.Text = subtitleText;
            SubtitleText.ClearValue(TextBlock.ForegroundProperty);
            SubtitleText.ClearValue(TextBlock.CharacterSpacingProperty);
        }

        SubtitleSlot.Visibility = SubtitleText.Text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        // The compact slot holds two title lines: one, then the subtitle line, when the title has one.
        TitleText.MaxLines = SubtitleSlot.Visibility == Visibility.Visible ? 1 : 2;
        TitleText.TextTrimming = TextTrimming.CharacterEllipsis;
        SubtitleText.TextTrimming = TextTrimming.CharacterEllipsis;
    }

    internal void AttachTitleShadows()
    {
        AttachTitleShadow(TitleText, TitleShadow);
        AttachTitleShadow(SubtitleText, SubtitleShadow);
    }

    private static void AttachTitleShadow(TextBlock text, FrameworkElement host)
    {
        // TvDetailHero.kt's heroDisplayHero shadow is in px, not dp: Android TV density 2
        // halves blur 16 / y 4 to blur 8 / y 2 on Bale's dp-equivalent canvas.
        // A text alpha mask keeps black @ 0.55 on the glyphs, not a rectangular title slot.
        UiShadow.Attach(host, text, new UiShadow.Settings(Colors.Black, 0.55f, 8, 2));
    }


}
