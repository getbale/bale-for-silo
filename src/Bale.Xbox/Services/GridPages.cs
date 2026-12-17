using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>The page a catalog grid opens in: RustGridPage, which draws every grid source (RustGridPages.Supports).</summary>
internal static class GridPages
{
    internal static Type For(ICatalogGridSource source) => typeof(RustGridPage);
}
