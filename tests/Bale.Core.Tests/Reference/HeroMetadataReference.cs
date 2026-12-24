// The C# originals of a metadata line's parts, before the Rust port (docs/rust-port.md, "Page data"), for differential tests
// only: HeroMetadata.FromCard and Facts, and DetailFeed.OutOfTen.
using System.Globalization;
using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Date = Microsoft.Kiota.Abstractions.Date;

namespace Bale.Core.Tests.Reference;

internal static class HeroMetadataReference
{
    public static HeroMetadata FromCard(CatalogItem item) => new(
        string.IsNullOrWhiteSpace(item.ContentRating) ? null : item.ContentRating.Trim().ToUpperInvariant(),
        Facts(item.Type, item.Year, BrowseFeedReference.LengthMinutes(item.Runtime, item.DurationSeconds),
            airDate: item.Type == "episode" ? item.ReleaseDate : null),
        RawRatings(item.RatingImdb, item.RatingTmdb), HeroMetadata.SourceTokens(item.Type, item.Genres));

    /// <summary>
    /// List rows carry no server-chosen ratings list, only the raw IMDb and TMDB scores, so a card shows the list an
    /// older server implies: IMDb then TMDB, never Rotten Tomatoes (DisplayRating.swift fallback).
    /// </summary>
    public static IReadOnlyList<DisplayRating> RawRatings(double? imdb, double? tmdb) =>
        new[] { OutOfTen("imdb", "IMDb", imdb), OutOfTen("tmdb", "TMDB", tmdb) }.OfType<DisplayRating>().ToList();

    public static DisplayRating? OutOfTen(string source, string name, double? value) =>
        value is > 0 and <= 10 && double.IsFinite(value.Value)
            ? new DisplayRating(source, name, (Math.Round(value.Value * 10, MidpointRounding.AwayFromZero) / 10).ToString("0.0", CultureInfo.InvariantCulture))
            : null;

    /// <summary>TVDetailHero: release year and length, with the season count used for series.</summary>
    public static IReadOnlyList<string> Facts(string? type, long? year, long? runtime, long? seasons = null, Date? airDate = null)
    {
        var facts = new List<string>();
        if (airDate is { } aired)
            facts.Add(new DateOnly(aired.Year, aired.Month, aired.Day).ToString("MMM d, yyyy", CultureInfo.GetCultureInfo("en-US")));
        else if (year is > 0) facts.Add(year.Value.ToString(CultureInfo.InvariantCulture));
        if (type == "series")
        {
            if (seasons is > 0 and var count) facts.Add($"{count} Season{(count == 1 ? string.Empty : "s")}");
        }
        else if (BrowseFeedReference.Runtime(runtime) is { } length)
        {
            facts.Add(length);
        }

        return facts;
    }
}
