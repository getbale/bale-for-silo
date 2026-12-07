using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Services;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

/// <summary>Title art, facts, synopsis and credits shared by landing and Detail.</summary>
public sealed partial class TitleBlock : UserControl
{
    private DetailFirstScreenLayout? _compact;
    private const int CompactTitleWidth = 440;
    private const int CompactSynopsisWidth = 390;
    private bool _defaultLanding;
    private bool _layoutV2;
    private TextBlock? _v2Synopsis;

    public TitleBlock() => InitializeComponent();

    internal Grid TitleContainer => TitleSlot;
    internal StackPanel HeadingGroup => TextTitle;
    internal TextBlock Heading => TitleText;
    internal Image Logo => TitleLogo;
    internal TextBlock Overview => _v2Synopsis ?? Synopsis;
    internal Button OverviewButton => SynopsisButton;
    internal TextBlock Credit => CreditLine;

    internal void UseCompactLayout(DetailFirstScreenLayout layout)
    {
        _compact = layout;
        Height = layout.TitleBlockHeight;
        Width = CompactTitleWidth;
        Editorial.VerticalAlignment = VerticalAlignment.Top;
        TitleSlot.Height = layout.TitleHeight;
        TitleSlot.MaxWidth = CompactTitleWidth;
        // Two title lines at the Detail title size, or one with a subtitle line (SetTitle); a logo fills the same slot.
        TitleText.LineHeight = layout.Type.TitleLine;
        SubtitleText.MaxLines = 1;
        TitleLogo.MaxHeight = layout.TitleHeight;
        TitleLogo.MaxWidth = CompactTitleWidth;
        MetadataRow.Height = layout.Type.Metadata;
        MetadataRow.Margin = TopGap(layout.SectionGap);
        Metadata.Visibility = Visibility.Collapsed;
        CompactMetadata.Visibility = Visibility.Visible;
        MetadataLead.Spacing = 2 * layout.Unit;
        MetadataTail.FontSize = DetailPreviewLayout.MetadataFontSize;
        SynopsisButton.Margin = TopGap(layout.Unit);
        Synopsis.Width = CompactSynopsisWidth;
        // The credit follows the actual text within a band that fits the three-line case.
        SynopsisButton.Height = double.NaN;
        Synopsis.LineHeight = layout.Type.SynopsisLine;
        Synopsis.MaxLines = DetailFirstScreenLayout.SynopsisLines;
        Synopsis.MaxHeight = layout.SynopsisHeight;
        CreditLine.Margin = TopGap(layout.Unit);
        CreditLine.Height = layout.Type.Credit;
    }

    internal void UseLayoutV2(LayoutTokens tokens)
    {
        _layoutV2 = true;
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
        Metadata.Visibility = Visibility.Collapsed;
        CompactMetadata.Visibility = Visibility.Visible;
        LayoutV2.TextLine(MetadataTail, tokens.Body);

        SynopsisButton.Margin = TopGap(info.Synopsis.Top - info.Metadata.Bottom);
        _v2Synopsis = LayoutV2.ConfigureSynopsisButton(SynopsisButton, V2ButtonTemplateSource.Template, Synopsis.Foreground);

        CreditLine.Margin = TopGap(info.Details.Top - info.Synopsis.Bottom);
        LayoutV2.TextLine(CreditLine, tokens.Body);
    }

    private static Thickness TopGap(double gap) => new(0, gap, 0, 0);

    internal void UseDefaultLandingLayout()
    {
        _defaultLanding = true;
        Editorial.Spacing = 6;
        TitleSlot.Height = double.NaN;
        TitleSlot.HorizontalAlignment = HorizontalAlignment.Stretch;
        TextTitle.VerticalAlignment = VerticalAlignment.Center;
        TitleText.Style = null;
        TitleText.FontSize = 37.8;
        TitleText.FontWeight = Windows.UI.Text.FontWeights.Black;
        TitleText.LineHeight = 43.5;
        TitleText.LineStackingStrategy = LineStackingStrategy.BlockLineHeight;
        TitleText.TextWrapping = TextWrapping.Wrap;
        TitleText.MaxLines = 2;
        TitleText.TextTrimming = TextTrimming.CharacterEllipsis;
        TitleLogo.MaxHeight = double.PositiveInfinity;
        TitleLogo.MaxWidth = 440;
        TitleLogo.VerticalAlignment = VerticalAlignment.Stretch;
        MetadataRow.Margin = new Thickness(0);
        Metadata.Spacing = 4;
        SynopsisButton.Margin = new Thickness(0);
        SynopsisButton.Height = double.NaN;
        Synopsis.Width = double.NaN;
        Synopsis.MaxWidth = 390;
        Synopsis.FontSize = 13.8;
        Synopsis.LineHeight = 18.6;
        Synopsis.MaxLines = 2;
        Synopsis.Foreground = new SolidColorBrush(Color.FromArgb(0xBF, 0xED, 0xED, 0xED));
        CreditLine.Margin = new Thickness(0, -4, 0, 0);
        CreditLine.Height = 20;
        CreditLine.FontSize = 12;
        CreditLine.Foreground = new SolidColorBrush(Color.FromArgb(0xB3, 0xED, 0xED, 0xED));
        CreditLine.FontWeight = Windows.UI.Text.FontWeights.Normal;
    }

    internal void SetOverview(string? overview)
    {
        var text = Overview;
        if (text.Text != (overview ?? string.Empty)) text.Text = overview ?? string.Empty;
        if (_compact is not null)
            SynopsisButton.Visibility = string.IsNullOrWhiteSpace(overview) ? Visibility.Collapsed : Visibility.Visible;
    }

    internal void SetCredit(string? credit)
    {
        if (CreditLine.Text != (credit ?? string.Empty)) CreditLine.Text = credit ?? string.Empty;
        if (_compact is not null)
            CreditLine.Visibility = string.IsNullOrWhiteSpace(credit) ? Visibility.Collapsed : Visibility.Visible;
    }

    /// <summary>
    /// The compact line, landing and Detail alike (TVDetailHero.factsRow): the outlined rating badge leads, then the facts,
    /// the TMDB mark and score (RatingMark) and the type and genres, with dimmed dots between them, each one spacing step
    /// apart. Only the last token trims, so the line never wraps (TVDetailHero: genres give way before any score).
    /// </summary>
    internal void SetMetadata(HeroMetadata? metadata)
    {
        if (_layoutV2)
        {
            MetadataTail.Text = LayoutV2Editorial.Metadata(metadata);
            return;
        }

        var textColor = Color.FromArgb(0xE0, 0xFF, 0xFF, 0xFF);
        var dotColor = Color.FromArgb(0x73, 0xFF, 0xFF, 0xFF);
        MetadataLead.Children.Clear();
        MetadataTail.Text = string.Empty;
        if (metadata is not null)
        {
            if (metadata.ContentRating is { } rating) MetadataLead.Children.Add(Chip(rating));
            var tokens = 0;
            void Add(UIElement token)
            {
                if (tokens++ > 0) MetadataLead.Children.Add(Fact("·", dotColor));
                MetadataLead.Children.Add(token);
            }

            foreach (var fact in metadata.Leading) Add(Fact(fact, textColor));
            if (metadata.Tmdb is { } tmdb) Add(RatingMark.Build(tmdb, DetailPreviewLayout.MetadataFontSize));
            for (var i = 0; i < metadata.Trailing.Count - 1; i++) Add(Fact(metadata.Trailing[i], textColor));
            if (metadata.Trailing.Count > 0)
            {
                if (tokens > 0) MetadataLead.Children.Add(Fact("·", dotColor));
                MetadataTail.Text = metadata.Trailing[^1];
            }
        }

        // The tail sits in the next column, outside the panel's spacing.
        MetadataTail.Margin = new Thickness(MetadataLead.Children.Count > 0 ? MetadataLead.Spacing : 0, 0, 0, 0);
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
        if (_compact is not null || _layoutV2)
        {
            // The compact slot holds two title lines: one, then the subtitle line, when the title has one.
            TitleText.MaxLines = SubtitleSlot.Visibility == Visibility.Visible ? 1 : 2;
            TitleText.TextTrimming = TextTrimming.CharacterEllipsis;
            SubtitleText.TextTrimming = TextTrimming.CharacterEllipsis;
        }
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

    /// <summary>
    /// TvDetailHero.MetadataRow / TvFactsRow: the outlined content-rating chip leads, then facts,
    /// external ratings and the type and genres, with dots between them. Built in code: resources
    /// can't be read from code under AOT.
    /// </summary>
    internal void SetMetadata(string? contentRating, IReadOnlyList<string> facts, IReadOnlyList<DisplayRating> ratings, IReadOnlyList<string> trailing)
    {
        var textColor = _defaultLanding ? Color.FromArgb(0xBF, 0xED, 0xED, 0xED) : Color.FromArgb(0xE0, 0xFF, 0xFF, 0xFF);
        var dotColor = _defaultLanding ? textColor : Color.FromArgb(0x73, 0xFF, 0xFF, 0xFF);
        Metadata.Children.Clear();
        if (contentRating is not null)
        {
            Metadata.Children.Add(Chip(contentRating));
        }

        var tokens = 0;
        void Add(UIElement token)
        {
            if (tokens++ > 0)
            {
                Metadata.Children.Add(Fact("·", dotColor));
            }

            Metadata.Children.Add(token);
        }

        foreach (var fact in facts)
        {
            Add(Fact(fact, textColor));
        }

        foreach (var rating in ratings)
        {
            Add(RatingMark.Build(rating, 12));
        }

        foreach (var token in trailing)
        {
            Add(Fact(token, textColor));
        }
    }

    private TextBlock Fact(string text, Color color) => new()
    {
        Text = text,
        FontSize = 12,
        FontWeight = Windows.UI.Text.FontWeights.Medium,
        Foreground = new SolidColorBrush(color),
        VerticalAlignment = VerticalAlignment.Center,
        TextTrimming = _defaultLanding ? TextTrimming.CharacterEllipsis : TextTrimming.None,
    };

    /// <summary>TvDetailHero.RatingChip: 0.75 px white @ 70% outline, 2.5 px corners.</summary>
    private Border Chip(string text) => new()
    {
        BorderBrush = new SolidColorBrush(Color.FromArgb(0xB3, 0xFF, 0xFF, 0xFF)),
        BorderThickness = new Thickness(0.75),
        CornerRadius = new CornerRadius(2.5),
        Padding = _defaultLanding ? new Thickness(6, 1, 6, 1) : new Thickness(6, 1.5, 6, 1.5),
        Margin = new Thickness(0, 0, _defaultLanding ? 4 : 0, 0),
        VerticalAlignment = VerticalAlignment.Center,
        Child = new TextBlock
        {
            Text = text,
            FontSize = _defaultLanding ? 9.5 : DetailPreviewLayout.RatingFontSize,
            FontWeight = _defaultLanding ? Windows.UI.Text.FontWeights.SemiBold : Windows.UI.Text.FontWeights.Black,
            CharacterSpacing = 30,
            Foreground = new SolidColorBrush(Colors.White),
        },
    };
}
