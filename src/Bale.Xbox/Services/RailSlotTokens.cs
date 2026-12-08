using Bale.Core.Browse;
using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>
/// Publishes the computed <see cref="RailSlotLayout"/> tokens to Application.Resources in OnLaunched,
/// using a fresh merged ResourceDictionary without editing Source-loaded dictionaries.
/// </summary>
internal static class RailSlotTokens
{
    internal static void Apply(Func<ResourceDictionary> getResources)
    {
        try
        {
            var resources = getResources();
            // Browse binds each row's dimensions from its preset, with per-cover heights for square art.
            var poster = RailSlotLayout.HomePoster;
            var landscape = RailSlotLayout.HomeLandscape;
            // Every MediaGrid preset has the same side insets. Keep each page's vertical rhythm.
            var grid = MediaGridSpec.Posters.Frame;
            Thickness GridPadding(double top, double bottom) => new(grid.SideInset, top, grid.TrailingInset, bottom);
            var overlay = new ResourceDictionary
            {
                ["SkylineHomePosterWidth"] = poster.CardWidth,
                ["SkylineHomePosterHeight"] = poster.CardHeight,
                ["SkylineHomeLandscapeWidth"] = landscape.CardWidth,
                ["SkylineHomeLandscapeHeight"] = landscape.CardHeight,
                ["SkylinePersonPagePadding"] = GridPadding(24, 36),
                ["SkylineCatalogPagePadding"] = GridPadding(30, 40),
                ["SkylineSearchResultsPadding"] = GridPadding(2, 40),
                ["SkylineSearchPeopleSectionMargin"] = new Thickness(-grid.SideInset, 12, -grid.TrailingInset, 0),
            };

            resources.MergedDictionaries.Add(overlay);
        }
        catch (Exception ex)
        {
            Log.Error("Slot layout tokens", ex);
        }
    }
}
