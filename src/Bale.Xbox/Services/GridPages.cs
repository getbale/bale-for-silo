using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>The page a catalog grid opens in: RustGridPage under the debug switch rust-grid where it can draw it.</summary>
internal static class GridPages
{
    internal static Type For(ICatalogGridSource source)
    {
#if DEBUG_SERVER
        if (DebugRustGrid.Enabled && RustGridPages.Supports(source)) return typeof(RustGridPage);
#endif
        return typeof(CatalogGridPage);
    }
}
