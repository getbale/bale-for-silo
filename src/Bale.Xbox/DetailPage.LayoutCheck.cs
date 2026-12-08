#if DEBUG_SERVER
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls.Primitives;
using Check = Bale.Core.Layout.LayoutCheck;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    /// <summary>
    /// The Detail elements bale-debug.sh layout-check measures (DebugServer.LayoutCheck.cs), or null outside layout v2 or
    /// before the item has loaded. A series is the page with season tabs; its first row is the tabs and its episodes.
    /// </summary>
    internal DebugLayoutCheckParts? DebugLayoutCheckParts()
    {
        if (_detail is null) return null;
        var sections = SupportingSections.Children.OfType<FrameworkElement>()
            .Where(section => section.Visibility == Visibility.Visible).ToList();
        var candidates = sections.Select(section => section is MediaRail sectionRail
            ? DebugServer.RowCandidate(SectionName(section), section, DebugServer.Named(sectionRail, "HeaderTitle"), sectionRail)
            : DebugServer.RowCandidate(SectionName(section), section, null, null)).ToList();
        var buttons = new List<(string Name, ButtonBase Button)> { ("Play", PlayButton), ("Restart", StartOverButton) };
        if (_v2Trailer is { } trailer) buttons.Add(("Trailer", trailer));
        buttons.Add(("Watchlist", WatchlistButton));
        buttons.Add(("More", MoreButton));
        buttons.RemoveAll(entry => entry.Button.Visibility != Visibility.Visible);

        if (EpisodesSection.Visibility == Visibility.Visible)
        {
            var firstTab = DebugServer.Descendants(Seasons).OfType<ToggleButton>()
                .Where(tab => tab.Visibility == Visibility.Visible)
                .OrderBy(tab => DebugServer.LeftOf(tab)).FirstOrDefault();
            // The following section is the nearest supporting section below the season tabs, by position.
            var below = Check.FollowingRow(candidates, DebugServer.TopOf(EpisodesSection));
            var following = below < 0 ? null : sections[below];
            return new(LayoutCheckPage.DetailSeries, (FrameworkElement?)firstTab ?? SeasonBand, EpisodeShelf,
                LayoutCardShape.Wide, following, following is null ? null : SectionName(following), Actions, buttons);
        }

        // The first section is the shown one that holds focus or sits nearest the first-row line; the next is below it.
        var pick = Check.PickRows(LayoutV2.Tokens, candidates);
        var first = pick.First < 0 ? null : sections[pick.First];
        var next = pick.Following < 0 ? null : sections[pick.Following];
        var rail = first as MediaRail;
        LayoutCardShape? shape = first switch
        {
            _ when ReferenceEquals(first, CastSection) => LayoutCardShape.Cast,
            _ when ReferenceEquals(first, TrailersSection) => LayoutCardShape.Wide,
            MediaRail => LayoutCardShape.Poster, // Similar and Collections
            _ => null,
        };
        var heading = rail is null ? first : DebugServer.Named(rail, "HeaderTitle");
        return new(LayoutCheckPage.DetailMovie, heading, rail, shape, next, next is null ? null : SectionName(next),
            Actions, buttons);
    }

    private string SectionName(FrameworkElement section) =>
        section is MediaRail { Title: { Length: > 0 } title } ? title : section.Name;
}
#endif
