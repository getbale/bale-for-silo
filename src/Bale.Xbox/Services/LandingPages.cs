namespace Bale.Xbox.Services;

/// <summary>The page a landing (Home, a library's Recommended, For You) opens in: RustLandingPage under the debug switch
/// rust-landing, else BrowsePage. Both take BrowsePage's parameters.</summary>
internal static class LandingPages
{
    internal static Type Type
    {
        get
        {
            if (RustLandingSwitch.Enabled) return typeof(RustLandingPage);
            return typeof(BrowsePage);
        }
    }
}
