namespace Bale.Xbox.Services;

/// <summary>The page a landing (Home, a library's Recommended, For You) opens in, and its string parameters.</summary>
internal static class LandingPages
{
    public const string HomeParameter = "home";
    public const string ForYouParameter = "foryou";

    internal static Type Type => typeof(RustLandingPage);
}
