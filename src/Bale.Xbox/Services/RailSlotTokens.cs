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
            var overlay = new ResourceDictionary
            {
                ["SkylineHomePosterWidth"] = poster.CardWidth,
                ["SkylineHomePosterHeight"] = poster.CardHeight,
                ["SkylineHomeLandscapeWidth"] = landscape.CardWidth,
                ["SkylineHomeLandscapeHeight"] = landscape.CardHeight,
            };

            resources.MergedDictionaries.Add(overlay);
        }
        catch (Exception ex)
        {
            Log.Error("Slot layout tokens", ex);
        }
    }
}
