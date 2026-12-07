using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.UI;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Animation;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private static readonly SolidColorBrush V2ActionFill = new(Colors.White) { Opacity = LayoutColors.RestFillOpacity };
    private static readonly SolidColorBrush V2PlayText = new(Colors.Black);
    private TextBlock? _v2PlayLabel;
    private TextBlock? _v2Remaining;
    private Border? _v2PlayChrome;
    private Button? _v2Trailer;
    private Viewbox? _v2WatchlistAdd;
    private Viewbox? _v2WatchlistAdded;

    private bool TryConfigureLayoutV2()
    {
        var setup = new LayoutV2Setup();
        try
        {
            ConfigureLayoutV2(setup);
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Detail layout v2, restoring v1", ex);
            setup.RollBack();
            _v2PlayLabel = _v2Remaining = null;
            _v2PlayChrome = null;
            _v2Trailer = null;
            _v2WatchlistAdd = _v2WatchlistAdded = null;
            return false;
        }
    }

    private void ConfigureLayoutV2(LayoutV2Setup setup)
    {
        var tokens = LayoutV2.Tokens;
        ConfigureV2Actions(setup);
        setup.Remember(this, UseLayoutRoundingProperty, BackgroundProperty);
        setup.Remember(Wash, VisibilityProperty);
        setup.Remember(ArtBox, VisibilityProperty);
        setup.Remember(PageContent, StackPanel.PaddingProperty);
        setup.Remember(Hero, MarginProperty, HorizontalAlignmentProperty, StackPanel.SpacingProperty);
        setup.Remember(PlaybackBlock, VisibilityProperty);
        setup.Remember(ActionsRow, MarginProperty);
        setup.Remember(Actions, HeightProperty);
        setup.Remember(ActionStatus, MarginProperty, VerticalAlignmentProperty, HorizontalAlignmentProperty, IsHitTestVisibleProperty);
        setup.Remember(SupportingSections, MarginProperty, StackPanel.SpacingProperty);
        setup.Remember(DetailsSection, MarginProperty);
        setup.Remember(EpisodesSection, MarginProperty, MinHeightProperty);
        setup.Remember(SeasonBand, HeightProperty);
        setup.Remember(EpisodeRailBand, MarginProperty, HeightProperty);
        setup.Remember(NoEpisodes, TextBlock.PaddingProperty);

        var statusIndex = ActionsRow.Children.IndexOf(ActionStatus);
        setup.OnRollback(() =>
        {
            if (Root.Children.Contains(ActionStatus)) Root.Children.Remove(ActionStatus);
            if (!ActionsRow.Children.Contains(ActionStatus)) ActionsRow.Children.Insert(statusIndex, ActionStatus);
        });
        var loadingChildren = EpisodesLoading.Children.ToArray();
        setup.OnRollback(() =>
        {
            EpisodesLoading.Children.Clear();
            foreach (var child in loadingChildren) EpisodesLoading.Children.Add(child);
        });
        UseLayoutRounding = false;
        Background = null;
        Wash.Visibility = ArtBox.Visibility = Visibility.Collapsed;
        PageContent.Padding = new Thickness(0, 0, 0, tokens.SafeTop + tokens.GapLarge);
        Hero.Margin = new Thickness(tokens.ContentLeft, tokens.InfoBox.Buttons.Top,
            tokens.Platform.Width - tokens.ContentRight, 0);
        Hero.HorizontalAlignment = HorizontalAlignment.Stretch;
        Hero.Spacing = 0;
        PlaybackBlock.Visibility = Visibility.Collapsed;
        ActionsRow.Margin = new Thickness(0);
        Actions.Height = tokens.ButtonHeight;
        ActionsRow.Children.Remove(ActionStatus);
        ActionStatus.Margin = new Thickness(tokens.ContentLeft, tokens.InfoBox.Buttons.Bottom, tokens.Platform.Width - tokens.ContentRight, 0);
        LayoutV2.TextLine(ActionStatus, tokens.Caption, setup);
        ActionStatus.VerticalAlignment = VerticalAlignment.Top;
        ActionStatus.HorizontalAlignment = HorizontalAlignment.Right;
        ActionStatus.IsHitTestVisible = false;
        Root.Children.Insert(Root.Children.IndexOf(PageScroller) + 1, ActionStatus);

        SupportingSections.Margin = LayoutV2.TopGap(tokens.DetailLeadGap);
        SupportingSections.Spacing = 0;
        DetailsSection.Margin = new Thickness(tokens.ContentLeft, 0, tokens.Platform.Width - tokens.ContentRight, 0);
        EpisodesSection.Margin = LayoutV2.TopGap(tokens.DetailLeadGap);
        EpisodesSection.MinHeight = tokens.PinnedRowMinimumHeight;
        SeasonBand.Height = tokens.TabHeight;
        EpisodeRailBand.Margin = LayoutV2.TopGap(tokens.SeasonRailGap);
        EpisodeRailBand.Height = tokens.EpisodeRailHeight;
        NoEpisodes.Padding = new Thickness(tokens.ContentLeft, tokens.FocusReach, 0, 0);
        LayoutV2.TextLine(NoEpisodes, tokens.Body, setup);
        NoEpisodes.Height = double.NaN;
        ConfigureV2EpisodeSkeleton();

        CastSection.UseLayoutV2(LayoutV2.Cast, setup: setup);
        EpisodeShelf.UseLayoutV2(LayoutV2.Wide, hasHeading: false, setup: setup);
        TrailersSection.UseLayoutV2(LayoutV2.Wide, setup: setup);
        SimilarSection.UseLayoutV2(LayoutV2.Poster, setup: setup);
        CollectionsSection.UseLayoutV2(LayoutV2.Poster, setup: setup);
        var fade = EdgeFade.Attach(PageScroller, vertical: true, topFade: tokens.InfoBoxTopFade);
        setup.OnRollback(fade.Dispose);
        PageScroller.ViewChanged += (_, _) => UpdateCompactHeroScroll();
    }

    private void ConfigureV2EpisodeSkeleton()
    {
        var tokens = LayoutV2.Tokens;
        var argb = LayoutColors.PanelSurface;
        var surface = new SolidColorBrush(Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb));
        var skeleton = new StackPanel
        {
            Margin = new Thickness(tokens.ContentLeft, tokens.FocusReach, 0, 0),
            Orientation = Orientation.Horizontal,
            Spacing = tokens.GapMedium,
        };
        for (var i = 0; i < tokens.Wide.Count; i++)
            skeleton.Children.Add(new Border
            {
                Width = tokens.Wide.Width, Height = tokens.Wide.Height, VerticalAlignment = VerticalAlignment.Top,
                CornerRadius = new CornerRadius(tokens.CardRadius), Background = surface,
            });
        EpisodesLoading.Children.Clear();
        EpisodesLoading.Children.Add(skeleton);
    }

    private void ConfigureV2Actions(LayoutV2Setup setup)
    {
        var tokens = LayoutV2.Tokens;
        var settings = new UISettings();
        var template = V2ButtonTemplateSource.Template
            ?? throw new InvalidOperationException("Detail layout v2 button template is missing");
        _v2PlayLabel = Label(PlayLabel.Text, V2PlayText);
        var playContent = ActionContent(LucideIcon.Create(LucidePaths.Play, tokens.ButtonIconSize, ink: "Black", filled: true));
        _v2Remaining = Label(string.Empty, new SolidColorBrush(Color.FromArgb(255, 85, 85, 85)));
        playContent.Children.Add(_v2PlayLabel);
        playContent.Children.Add(_v2Remaining);
        setup.Remember(PlayButton, AutomationProperties.NameProperty);
        _v2PlayChrome = Configure(PlayButton, playContent, new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0), primary: true);
        Secondary(StartOverButton, Icon(LucidePaths.RotateCcw), "Start Over");

        var trailer = new Button { Name = "TrailerButton", Visibility = Visibility.Collapsed };
        _v2Trailer = trailer;
        trailer.Click += OnV2TrailerClick;
        Secondary(trailer, Icon(LucidePaths.SquarePlay), "Trailer");
        setup.OnRollback(() => Actions.Items.Remove(trailer));
        Actions.Items.Insert(2, trailer);

        _v2WatchlistAdd = Icon(LucidePaths.Plus);
        _v2WatchlistAdded = Icon(LucidePaths.Check);
        _v2WatchlistAdded.Visibility = Visibility.Collapsed;
        Secondary(WatchlistButton, new Grid { Children = { _v2WatchlistAdd, _v2WatchlistAdded } }, "Watchlist");
        Configure(MoreButton, ActionContent(Icon(LucidePaths.Ellipsis)), new Thickness(0));
        MoreButton.Width = tokens.ButtonHeight;

        foreach (var selector in new[] { EditionSelector, VersionSelector, AudioSelector, SubtitleSelector })
        {
            var index = Actions.Items.IndexOf(selector);
            setup.OnRollback(() =>
            {
                if (!Actions.Items.Contains(selector)) Actions.Items.Insert(index, selector);
            });
            Actions.Items.RemoveAt(index);
        }

        Border Configure(Button button, UIElement content, Thickness padding, bool primary = false)
        {
            setup.Remember(button, HeightProperty, MarginProperty, WidthProperty, VerticalAlignmentProperty);
            button.Height = tokens.ButtonHeight;
            button.Margin = primary ? new Thickness(0) : new Thickness(tokens.ButtonGap, 0, 0, 0);
            button.Width = double.NaN;
            button.VerticalAlignment = VerticalAlignment.Top;
            return LayoutV2.Button(button, template, content, tokens.ButtonRadius, primary ? LayoutV2.White : V2ActionFill,
                padding, setup);
        }

        void Secondary(Button button, UIElement icon, string title)
        {
            var label = Label(title, LayoutV2.White);
            label.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var content = ActionContent(icon);
            content.HorizontalAlignment = HorizontalAlignment.Left;
            content.Children.Add(label);
            var circleInset = (tokens.ButtonHeight - tokens.ButtonIconSize) / 2;
            var expandedWidth = circleInset + tokens.ButtonIconSize + label.DesiredSize.Width + tokens.GapMedium;
            var chrome = Configure(button, content, new Thickness(circleInset, 0, 0, 0));
            var clip = new RectangleGeometry();
            content.Clip = clip;
            chrome.SizeChanged += (_, args) =>
            {
                clip.Rect = new Rect(0, 0, Math.Max(0, args.NewSize.Width - circleInset), tokens.ButtonHeight);
            };
            setup.Remember(button, AutomationProperties.NameProperty);
            AutomationProperties.SetName(button, title);
            Storyboard? motion = null;
            SetExpanded(false, animate: false);
            void Focused(object sender, RoutedEventArgs args) => SetExpanded(true, settings.AnimationsEnabled);
            void Blurred(object sender, RoutedEventArgs args) => SetExpanded(false, settings.AnimationsEnabled);
            button.GotFocus += Focused;
            button.LostFocus += Blurred;
            setup.OnRollback(() =>
            {
                motion?.Stop();
                button.GotFocus -= Focused;
                button.LostFocus -= Blurred;
            });

            void SetExpanded(bool expanded, bool animate)
            {
                var from = button.Width;
                motion?.Stop();
                label.Visibility = expanded ? Visibility.Visible : Visibility.Collapsed;
                // Use explicit widths so UWP re-lays the following buttons as this pill moves.
                button.Width = expanded ? expandedWidth : tokens.ButtonHeight;
                if (!animate || from == button.Width) return;
                motion = new Storyboard { FillBehavior = FillBehavior.Stop };
                TopBarChrome.AddMotion(motion, button, "Width", from, button.Width,
                    TopBarLayout.FocusMilliseconds, dependent: true);
                motion.Begin();
            }
        }

        TextBlock Label(string title, Brush ink)
        {
            var label = new TextBlock { Text = title, Foreground = ink, FontWeight = Windows.UI.Text.FontWeights.SemiBold };
            LayoutV2.CenterButtonLabel(label);
            label.Margin = label.Margin with { Left = tokens.GapSmall };
            return label;
        }

        Viewbox Icon(string path) => LucideIcon.Create(path, tokens.ButtonIconSize);

        static StackPanel ActionContent(UIElement icon) => new()
        {
            Orientation = Orientation.Horizontal,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            Children = { icon },
        };
    }

    private void OnActionPanelLoaded(object sender, RoutedEventArgs args)
    {
        if (UsesLayoutV2 && sender is StackPanel panel) panel.Spacing = 0;
    }

    private void OnSeasonPanelLoaded(object sender, RoutedEventArgs args)
    {
        if (!UsesLayoutV2 || sender is not StackPanel panel) return;
        var tokens = LayoutV2.Tokens;
        panel.Margin = new Thickness(tokens.ContentLeft, 0, tokens.Platform.Width - tokens.ContentRight, 0);
        panel.Spacing = tokens.GapSmall;
    }

    private void ShowV2Play(ItemDetail detail)
    {
        var resume = Core.Detail.PlayLabel.ResumeFor(detail, _playEpisode);
        var duration = detail.PlaysEpisodes ? _playEpisode?.DurationSeconds : detail.DurationSeconds;
        var presentation = LayoutV2Editorial.Resume(resume, duration);
        _v2PlayLabel!.Text = detail.PlaysEpisodes ? Core.Detail.PlayLabel.For(detail, _playEpisode)
            : resume is > 0 ? "Resume" : "Play";
        AutomationProperties.SetName(PlayButton, _v2PlayLabel.Text);
        if (_v2Remaining is { } remaining)
        {
            remaining.Text = presentation.Remaining ?? string.Empty;
            remaining.Visibility = presentation.Remaining is null ? Visibility.Collapsed : Visibility.Visible;
        }
        if (_v2PlayChrome is { } chrome)
            chrome.Background = V2PlayFill(presentation.Fraction);
        if (_v2Trailer is { } trailer)
            trailer.Visibility = HeroTrailer(detail) is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private static Brush V2PlayFill(double watchedFraction)
    {
        if (watchedFraction <= 0) return LayoutV2.White;

        var argb = LayoutColors.ProgressTint;
        var tint = Color.FromArgb((byte)(argb >> 24), (byte)(argb >> 16), (byte)(argb >> 8), (byte)argb);
        var fill = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0) };
        // Coincident stops put a hard edge at the watched fraction of the full rounded background (ui-spec §B.1).
        fill.GradientStops.Add(new GradientStop { Color = tint, Offset = 0 });
        fill.GradientStops.Add(new GradientStop { Color = tint, Offset = watchedFraction });
        fill.GradientStops.Add(new GradientStop { Color = Colors.White, Offset = watchedFraction });
        fill.GradientStops.Add(new GradientStop { Color = Colors.White, Offset = 1 });
        return fill;
    }

    private static TrailerCard? HeroTrailer(ItemDetail detail) =>
        detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is TrailerLink)
        ?? detail.Trailers.FirstOrDefault(card => TrailerLaunch.For(card) is ExtraPlayback);

    private async void OnV2TrailerClick(object sender, RoutedEventArgs args)
    {
        if (_detail is { } detail && HeroTrailer(detail) is { } trailer)
            await PlayTrailerAsync(trailer);
    }

    private void UpdateV2SupportingGaps()
    {
        var tokens = LayoutV2.Tokens;
        var episodesFirst = _detail?.PlaysEpisodes == true;
        var first = true;
        foreach (var child in SupportingSections.Children)
        {
            if (child is not FrameworkElement section) continue;
            var visible = section.Visibility == Visibility.Visible;
            if (section is MediaRail rail)
                rail.MinHeight = visible && first && !episodesFirst ? tokens.PinnedRowMinimumHeight : 0;
            if (!visible) continue;
            var inset = ReferenceEquals(section, DetailsSection) ? tokens.ContentLeft : 0;
            section.Margin = new Thickness(inset, first ? 0 : tokens.GapMedium, inset, 0);
            first = false;
        }
        SupportingSections.Margin = LayoutV2.TopGap(episodesFirst ? tokens.GapMedium : tokens.DetailLeadGap);
    }

    private (DetailMoreAction Action, string Label, string? Value)[] V2PlaybackActions()
    {
        if (PlaybackDetail is not { } detail) return [];
        var selection = _playbackSelections.For(detail);
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        var edition = version is null ? null
            : PlaybackEditions.Current(PlaybackEditions.For(detail.Versions, detail.PlaybackVariants), version)?.Label;
        (PlaybackSelectorKind Kind, DetailMoreAction Action, string Label, string? Value)[] rows =
        [
            (PlaybackSelectorKind.Audio, DetailMoreAction.Audio, "Audio", _compactPlayback.Audio),
            (PlaybackSelectorKind.Subtitles, DetailMoreAction.Subtitles, "Subtitles", _compactPlayback.Subtitles),
            (PlaybackSelectorKind.Version, DetailMoreAction.Quality, "Quality", _compactPlayback.Version),
            (PlaybackSelectorKind.Edition, DetailMoreAction.Edition, "Edition", edition),
        ];
        return rows.Where(row => PlaybackFormatting.SelectorIsInteractive(row.Kind, detail, selection))
            .Select(row => (row.Action, row.Label, row.Value)).ToArray();
    }
}
