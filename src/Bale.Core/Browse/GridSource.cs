namespace Bale.Core.Browse;

/// <summary>
/// What a grid page shows, as the page's own code names it (native/bale-app/src/grid_page/source.rs). Rust names it when it asks
/// for the page; only this one is opened by the host. Two that show the same are equal.
/// </summary>
/// <param name="Json">The source's object.</param>
public sealed record GridSource(string Json)
{
    /// <summary>The titles watched, the last one first.</summary>
    public static GridSource History() => new("""{"kind":"history"}""");
}
