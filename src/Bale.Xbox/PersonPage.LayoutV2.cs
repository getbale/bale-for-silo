using System.Globalization;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.People;
using Bale.Core.Text;
using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox;

public sealed partial class PersonPage
{
    private readonly TextBlock _birthLine = new();
    private readonly TextBlock _libraryCount = new();
    private Ellipse? _roundPhoto;
    private Button? _bioButton;
    private TextBlock? _bioPreview;
    private SynopsisReaderContent? _biography;

    private void ConfigureLayoutV2()
    {
        var tokens = LayoutV2.Tokens;
        var info = tokens.InfoBox;
        UseLayoutRounding = false;
        Background = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.PageBackground));
        _works.UseScrollingHeaderRows();
        EmptyWorks.MoveToViewport(WorksFooter, Root);

        // Keep the info box and controls in the scrolling grid header. The first card carries its own focus headroom.
        var secondary = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.TextSecondary));
        var header = new Grid
        {
            Height = tokens.PersonFirstArtTop - tokens.FocusReach,
            Margin = new Thickness(0, 0, _works.Slots.Gap, 0),
        };
        var portraitSize = info.Logo.Height;
        var portrait = new Grid { Width = portraitSize, Height = portraitSize };
        var portraitBackground = new Ellipse { Fill = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.PanelSurface)) };
        _roundPhoto = new Ellipse();
        LayoutV2.TextLine(Initials, tokens.DialogTitle);
        Initials.FontFamily = LayoutV2.Inter;
        Initials.Foreground = secondary;
        Initials.VerticalAlignment = VerticalAlignment.Center;
        Initials.HorizontalAlignment = HorizontalAlignment.Center;

        // Reparent the v1 text and filter controls so their handlers and bindings stay intact.
        LegacyPortrait.Children.Remove(Initials);
        LegacyIdentity.Children.Remove(PersonName);
        LegacyWorksHeader.Children.Remove(Filters);

        portrait.Children.Add(portraitBackground);
        portrait.Children.Add(Initials);
        portrait.Children.Add(_roundPhoto);
        PlaceHeaderElement(header, portrait, info.Logo.Top);

        LayoutV2.TextLine(PersonName, tokens.PageTitle);
        PersonName.FontFamily = LayoutV2.Inter;
        PersonName.FontWeight = FontWeights.Bold;
        PersonName.Foreground = LayoutV2.White;
        PersonName.MaxWidth = tokens.ContentWidth - portraitSize - tokens.GapMedium;
        PlaceHeaderElement(header, PersonName, info.Logo.Bottom - tokens.PageTitle.LineHeight, portraitSize + tokens.GapMedium);

        LayoutV2.TextLine(_birthLine, tokens.Body);
        _birthLine.FontFamily = LayoutV2.Inter;
        _birthLine.Foreground = secondary;
        PlaceHeaderElement(header, _birthLine, info.Metadata.Top);

        _bioButton = new Button { Visibility = Visibility.Collapsed };
        AutomationProperties.SetName(_bioButton, "Biography");
        _bioPreview = LayoutV2.ConfigureSynopsisButton(_bioButton, V2ButtonTemplateSource.Template, LayoutV2.White);
        _bioButton.Click += OnBiographyClick;
        PlaceHeaderElement(header, _bioButton, info.Synopsis.Top);
        BiographyReader.Dismissed += RestoreBiographyFocus;

        LayoutV2.TextLine(_libraryCount, tokens.Body);
        _libraryCount.FontFamily = LayoutV2.Inter;
        _libraryCount.Foreground = LayoutV2.CaptionColor;
        PlaceHeaderElement(header, _libraryCount, info.Details.Top);

        var heading = new TextBlock
        {
            Text = "In Your Library",
            FontFamily = LayoutV2.Inter,
            FontWeight = FontWeights.SemiBold,
            Foreground = LayoutV2.White,
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(0, 0, tokens.GapMedium, 0),
        };
        LayoutV2.TextLine(heading, tokens.Heading);
        var headingLine = new StackPanel { Height = tokens.PillHeight, Orientation = Orientation.Horizontal, Spacing = tokens.GapSmall };
        headingLine.Children.Add(heading);
        headingLine.Children.Add(Filters);
        PlaceHeaderElement(header, headingLine, tokens.PersonFilterTop);
        Works.Header = header;

        ConfigureLayoutV2Errors();
    }

    private static void PlaceHeaderElement(Grid header, FrameworkElement element, double top, double left = 0)
    {
        element.Margin = new Thickness(left, top, 0, 0);
        element.HorizontalAlignment = HorizontalAlignment.Left;
        element.VerticalAlignment = VerticalAlignment.Top;
        header.Children.Add(element);
    }

    private void ConfigureLayoutV2Errors()
    {
        var tokens = LayoutV2.Tokens;
        LegacyProfileError.Children.Clear();
        ErrorPanel.Children.Clear();
        ProfileError.Style = null;
        ProfileError.Text = "Couldn't load this person.";
        RetryButton.Style = null;
        RetryButton.Content = "Retry";
        ErrorPanel.Children.Add(LayoutV2.ScreenCentredMessage(ProfileError, new TextBlock { Visibility = Visibility.Collapsed },
            RetryButton, out _));
        LayoutV2Pill.Attach(RetryButton, V2PillTemplateSource.Template);

        // The paging retry stays in the grid footer and follows the existing focus route.
        WorksFooter.Spacing = tokens.GapSmall;
        WorksError.Style = null;
        LayoutV2.TextLine(WorksError, tokens.Caption);
        WorksError.Foreground = LayoutV2.CaptionColor;
        WorksError.FontFamily = LayoutV2.Inter;
        WorksError.HorizontalAlignment = HorizontalAlignment.Center;
        WorksRetryButton.Style = null;
        WorksRetryButton.HorizontalAlignment = HorizontalAlignment.Center;
        LayoutV2Pill.Attach(WorksRetryButton, V2PillTemplateSource.Template);
    }

    private void OnFiltersPanelLoaded(object sender, RoutedEventArgs e)
    {
        if (LayoutV2.Enabled && sender is StackPanel panel) panel.Spacing = LayoutV2.Tokens.GapSmall;
    }

    private void ShowLayoutV2Profile(PersonProfile person)
    {
        var culture = CultureInfo.CurrentCulture;
        var initials = string.Concat(person.Name.Split(' ', StringSplitOptions.RemoveEmptyEntries).Take(2)
            .Select(word => StringInfo.GetNextTextElement(word).ToUpper(culture)));
        Initials.Text = initials;
        if (person.PhotoUrl is { } photo)
        {
            _roundPhoto!.Fill = new ImageBrush
            {
                ImageSource = Artwork.Load(photo, width: (int)Math.Ceiling(LayoutV2.Tokens.InfoBox.Logo.Height)),
                Stretch = Stretch.UniformToFill,
            };
        }

        var metadata = person.Metadata(DateOnly.FromDateTime(DateTime.Today));
        var facts = metadata.Count == 0 ? null : string.Join(" · ", metadata);
        _birthLine.Text = facts ?? string.Empty;
        _birthLine.Visibility = facts is null ? Visibility.Collapsed : Visibility.Visible;
        _biography = new(person.Name, facts, Tagline: null, Synopsis: person.Bio);
        _bioPreview!.Text = person.Bio ?? string.Empty;
        _bioButton!.Visibility = person.Bio is null ? Visibility.Collapsed : Visibility.Visible;
        ShowLoadedProfile();
    }

    private void UpdateLayoutV2Counts(PersonWorks works)
    {
        if (works.HasLoaded && (works.Total > 0 || !works.HasMore))
            _entry.KnownWorkCounts[works.Filter] = works.Total > 0 ? works.Total : works.Items.Count;
        ShowKnownWorkCounts();
    }

    private void ShowKnownWorkCounts()
    {
        var counts = _entry.KnownWorkCounts;
        foreach (var filter in _filters)
            filter.ShowCount(counts.TryGetValue(filter.Filter, out var count) ? count : null);
        _libraryCount.Text = counts.TryGetValue(PersonMediaFilter.All, out var total)
            ? CountFormat.Noun(total, "title", "titles") + " in your library" : string.Empty;
    }

    private void OnBiographyClick(object sender, RoutedEventArgs e)
    {
        if (_active && !BiographyReader.IsOpen && _biography is { Synopsis: not null } content)
            BiographyReader.ShowReader(content);
    }

    private void RestoreBiographyFocus()
    {
        if (!_active || _bioButton is not { } button) return;
        _works.Scroller?.ChangeView(null, 0, null);
        button.Focus(FocusState.Keyboard);
    }
}
