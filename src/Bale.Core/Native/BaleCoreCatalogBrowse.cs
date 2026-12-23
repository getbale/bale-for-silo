namespace Bale.Core.Native;

// The catalog's sort options (native/bale-core/src/catalog_browse.rs).

internal sealed record CatalogSortFieldDto(
    string Label,
    string Wire,
    bool DescendingByDefault,
    bool Personalized,
    int DirectionStyle,
    string? RatingSource);

internal sealed record CatalogSortRelevanceDto(int Kind, int Scope);

internal static class BaleCoreCatalogBrowse
{
    /// <summary>
    /// Lone surrogates can't cross as JSON (the writer rejects them). Every text these calls compare
    /// is matched against ASCII names, which U+FFFD never matches either, so replacing them keeps
    /// the answer.
    /// </summary>
    public static string? Scrub(string? value)
    {
        if (value is null) return null;
        foreach (var c in value)
        {
            if (char.IsSurrogate(c)) return System.Text.Encoding.UTF8.GetString(System.Text.Encoding.UTF8.GetBytes(value));
        }
        return value;
    }
}
