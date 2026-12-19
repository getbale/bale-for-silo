using Bale.Core.Native;

namespace Bale.Core.Browse;

/// <summary>
/// catalog/sort/CatalogSort.kt (silo-android shared): the media a sort list is for. A field applies
/// to a scope when the server can order that media by it (Latest Episode Added only orders series).
/// </summary>
public enum CatalogSortScope { Movie, Series, Episode, Audiobook, Ebook, Manga }

public enum CatalogSortRelevanceKind { Any, AllVideo, Only }

/// <summary>
/// CatalogSortRelevance: which fields a sort list offers, as the web client's relevance scope.
/// Any lists every field (cross-library lists such as Favorites/Watchlist), AllVideo only fields
/// that order movies, series and episodes alike (a mixed library with no side picked), Only the
/// fields for one scope (a movie or series library, or one side of a mixed library).
/// </summary>
public readonly record struct CatalogSortRelevance(CatalogSortRelevanceKind Kind, CatalogSortScope Scope = default)
{
    public static CatalogSortRelevance Any { get; } = new(CatalogSortRelevanceKind.Any);
    public static CatalogSortRelevance AllVideo { get; } = new(CatalogSortRelevanceKind.AllVideo);
    public static CatalogSortRelevance Only(CatalogSortScope scope) => new(CatalogSortRelevanceKind.Only, scope);

    /// <summary>Ebook and manga lists name Date Viewed and Plays "Date Read" and "Reads".</summary>
    public bool IsReading => Kind == CatalogSortRelevanceKind.Only && Scope is CatalogSortScope.Ebook or CatalogSortScope.Manga;

    /// <summary>
    /// CatalogSortRelevance.forLibrary: <paramref name="libraryType"/> is the library's type and
    /// <paramref name="mediaScope"/> the movie/series side a mixed library is browsed on, if any.
    /// Bale passes its tab scope ("movie", "series", "audiobook") as the type; a mixed library's
    /// tab side gives the same answer, and no scope (Music) is all-video, as upstream.
    /// </summary>
    public static CatalogSortRelevance ForLibrary(string? libraryType, string? mediaScope = null)
    {
        var result = BaleCoreNative.Call("catalog_sort.for_library", writer =>
        {
            writer.WriteString("library_type", BaleCoreCatalogBrowse.Scrub(libraryType));
            writer.WriteString("media_scope", BaleCoreCatalogBrowse.Scrub(mediaScope));
        }, BaleCoreJson.Default.CatalogSortRelevanceDto);
        return new((CatalogSortRelevanceKind)result.Kind, (CatalogSortScope)result.Scope);
    }

    internal void Write(System.Text.Json.Utf8JsonWriter writer)
    {
        writer.WriteNumber("kind", (int)Kind);
        writer.WriteNumber("scope", (int)Scope);
    }
}

/// <summary>CatalogSortDirectionStyle: how a field's two directions are named.</summary>
public enum CatalogSortDirectionStyle { Alphabetical, Chronological, Length, Magnitude, Count }

/// <summary>
/// CatalogSortField: the catalog sort fields in the web client's order and with its default
/// directions (silo-server web/src/lib/querySortOptions.ts). <see cref="Wire"/> is the server's
/// sort field; labels are the Android strings_catalog.xml English names.
/// </summary>
public sealed class CatalogSortField
{
    // The table lives in Rust (catalog_browse.rs FIELDS); declared first so the named fields below
    // can index it during static initialization.
    private static readonly CatalogSortField[] Table = BaleCoreNative.Call("catalog_sort.fields", _ => { },
        BaleCoreJson.Default.CatalogSortFieldDtoArray).Select((dto, index) => new CatalogSortField(dto, index)).ToArray();

    private readonly int _index;

    private CatalogSortField(CatalogSortFieldDto dto, int index)
    {
        _index = index;
        Label = dto.Label;
        Wire = dto.Wire;
        DescendingByDefault = dto.DescendingByDefault;
        Personalized = dto.Personalized;
        DirectionStyle = (CatalogSortDirectionStyle)dto.DirectionStyle;
        RatingSource = dto.RatingSource;
    }

    public string Label { get; }
    public string Wire { get; }
    public bool DescendingByDefault { get; }
    /// <summary>Ordered by this profile's own watching, so only offered where the server sorts per viewer.</summary>
    public bool Personalized { get; }
    public CatalogSortDirectionStyle DirectionStyle { get; }
    /// <summary>Offered only while the server shows this rating source.</summary>
    public string? RatingSource { get; }

    public static CatalogSortField Title { get; } = Table[0];
    public static CatalogSortField DateAdded { get; } = Table[1];
    public static CatalogSortField ReleaseDate { get; } = Table[2];
    public static CatalogSortField LatestEpisodeAirDate { get; } = Table[3];
    public static CatalogSortField LatestEpisodeAdded { get; } = Table[4];
    public static CatalogSortField Year { get; } = Table[5];
    public static CatalogSortField ContentRating { get; } = Table[6];
    public static CatalogSortField Duration { get; } = Table[7];
    public static CatalogSortField ImdbRating { get; } = Table[8];
    public static CatalogSortField TmdbRating { get; } = Table[9];
    public static CatalogSortField RtCriticRating { get; } = Table[10];
    public static CatalogSortField RtAudienceRating { get; } = Table[11];
    public static CatalogSortField Resolution { get; } = Table[12];
    public static CatalogSortField Bitrate { get; } = Table[13];
    public static CatalogSortField Progress { get; } = Table[14];
    public static CatalogSortField DateViewed { get; } = Table[15];
    public static CatalogSortField Plays { get; } = Table[16];
    public static CatalogSortField Author { get; } = Table[17];
    public static CatalogSortField Narrator { get; } = Table[18];
    public static CatalogSortField Series { get; } = Table[19];

    /// <summary>Every field, in display order.</summary>
    public static IReadOnlyList<CatalogSortField> All { get; } = Array.AsReadOnly(Table);

    /// <summary>CatalogSortText.kt labelRes: ebook and manga lists say "Date Read" and "Reads".</summary>
    public string LabelFor(CatalogSortRelevance relevance) => BaleCoreNative.Call("catalog_sort.label_for", writer =>
    {
        writer.WriteNumber("index", _index);
        relevance.Write(writer);
    }, BaleCoreJson.Default.String);

    /// <summary>CatalogSortText.kt directionLabelRes.</summary>
    public string DirectionLabel(bool descending) => BaleCoreNative.Call("catalog_sort.direction_label", writer =>
    {
        writer.WriteNumber("style", (int)DirectionStyle);
        writer.WriteBoolean("descending", descending);
    }, BaleCoreJson.Default.String);

    public bool AppliesTo(CatalogSortRelevance relevance) => BaleCoreNative.Call("catalog_sort.applies_to", writer =>
    {
        writer.WriteNumber("index", _index);
        relevance.Write(writer);
    }, BaleCoreJson.Default.Boolean);

    /// <summary>The field for a server sort value. Legacy aliases map as the web client maps them.</summary>
    public static CatalogSortField? FromWire(string? value) =>
        BaleCoreNative.Call("catalog_sort.from_wire", writer => writer.WriteString("value", BaleCoreCatalogBrowse.Scrub(value)),
            BaleCoreJson.Default.NullableInt32) is { } index ? Table[index] : null;

    /// <summary>
    /// CatalogSortField.options: the fields one list offers, in display order. A rating sort whose
    /// source the server doesn't show is left out. <paramref name="keep"/>, the field the list is
    /// sorted by now, is always listed, so a restored sort the list wouldn't offer stays visible.
    /// </summary>
    public static IReadOnlyList<CatalogSortField> Options(CatalogSortRelevance relevance, bool includePersonalized,
        IReadOnlySet<string> shownRatingSources, CatalogSortField? keep = null)
    {
        // The caller's set decides membership (its comparer may not be ordinal), so ask it here.
        var shown = Table.Select(field => field.RatingSource).OfType<string>().Where(shownRatingSources.Contains).ToArray();
        var indices = BaleCoreNative.Call("catalog_sort.options", writer =>
        {
            relevance.Write(writer);
            writer.WriteBoolean("include_personalized", includePersonalized);
            writer.WriteStartArray("shown_rating_sources");
            foreach (var source in shown) writer.WriteStringValue(source);
            writer.WriteEndArray();
            if (keep is null) writer.WriteNull("keep");
            else writer.WriteNumber("keep", keep._index);
        }, BaleCoreJson.Default.Int32Array);
        return indices.Select(index => Table[index]).ToList();
    }
}
