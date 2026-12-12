using System.Text;
using System.Text.Json;
using Bale.Core.Detail;

namespace Bale.Core.Browse;

/// <summary>One button of the Rust Detail page's action row (ui-pages.md B.1 "Action row").</summary>
/// <param name="Kind">play, restart, trailer, watchlist or more.</param>
/// <param name="Detail">Resume's time left, after the label.</param>
/// <param name="Progress">Resume's watched share (0 to 1), the tint in the white button.</param>
/// <param name="On">Watchlist: the title is on the list (the check icon).</param>
public sealed record RustDetailAction(string Kind, string Label, string? Detail = null, double? Progress = null, bool On = false);

/// <summary>A section of the Rust Detail page: cast circles, poster or wide cards, or the Details facts.</summary>
/// <param name="Shape">cast, poster, wide or facts.</param>
/// <param name="Roles">A cast card's role under its name, by card; empty for other shapes.</param>
/// <param name="Facts">The facts block's rows (shape facts; no cards): one focus stop.</param>
public sealed record RustDetailSection(string Title, string? Count, string Shape, IReadOnlyList<RustGridItem> Cards,
    IReadOnlyList<string> Roles, IReadOnlyList<DetailFact>? Facts = null)
{
    /// <summary>Its focus stops: the cards, or the facts block as one.</summary>
    public int Stops => Shape == "facts" ? (Facts is { Count: > 0 } ? 1 : 0) : Cards.Count;
}

/// <summary>
/// The JSON of bale_ui.dll's Detail page (native/bale-ui-ffi, `bale_ui_detail_set`; debug switch rust-detail): the
/// hero, the action row and the sections, from the same <see cref="ItemDetail"/> DetailPage shows. Picture keys are the
/// artwork URLs themselves.
/// </summary>
public static class RustDetailItems
{
    /// <summary>The hero as CompactHeroLayer.ShowDetail shows a movie: its facts, scores, synopsis and credit.</summary>
    public static RustLandingHero Hero(ItemDetail detail, string details)
    {
        var (title, subtitle) = DetailTitle.Split(detail.Title);
        var metadata = HeroMetadata.FromDetail(detail);
        return new(
            title.ToUpperInvariant(),
            detail.LogoUrl?.ToString(),
            detail.BackdropUrl?.ToString(),
            RustLandingItems.MetadataTexts(metadata),
            RustLandingItems.Ratings(metadata),
            (detail.Type == "episode" ? HeroMetadata.EpisodeSynopsis(detail.Subtitle, detail.Overview) : detail.Overview) ?? string.Empty,
            details,
            subtitle?.ToUpperInvariant() ?? string.Empty);
    }

    /// <summary>
    /// DetailPage.LayoutV2's row for a title: Play (Resume with its time left and tint), Start Over when there is a
    /// position, Trailer when there is one, Watchlist and More.
    /// </summary>
    public static IReadOnlyList<RustDetailAction> Actions(ItemDetail detail, bool hasTrailer)
    {
        var resume = PlayLabel.ResumeFor(detail, null);
        var presentation = LayoutV2Editorial.Resume(resume, detail.DurationSeconds);
        var actions = new List<RustDetailAction>
        {
            new("play", detail.PlaysEpisodes ? PlayLabel.For(detail, null) : resume is > 0 ? "Resume" : "Play",
                presentation.Remaining, presentation.Remaining is null ? null : presentation.Fraction),
        };
        if (resume is > 0) actions.Add(new("restart", "Start Over"));
        if (hasTrailer) actions.Add(new("trailer", "Trailer"));
        actions.Add(new("watchlist", "Watchlist", On: detail.Flags.InWatchlist));
        actions.Add(new("more", "More"));
        return actions;
    }

    /// <summary>
    /// DetailPage.ShowCast: the server's cast order, at most 24 people (TvCastCrewSection.kt). The count is its full,
    /// loaded list (B.1 "Row headings on Detail"); bale_ui shows it when the row holds more than its slots.
    /// </summary>
    public static RustDetailSection Cast(ItemDetail detail)
    {
        var members = detail.Cast.Take(24).ToList();
        var cards = members.Select((member, index) => new RustGridItem(member.PersonId ?? $"cast:{index}", member.Name, member.Name,
            member.PhotoUrl?.ToString(), null, false, null, Array.Empty<RustGridBadge>())).ToList();
        return new("Cast & Crew", Count(cards.Count), "cast", cards, members.Select(member => member.Role ?? string.Empty).ToList());
    }

    /// <summary>DetailPage.ShowSupportingSections: Trailers &amp; More as wide cards, keyed by the trailer's key, with its count.</summary>
    public static RustDetailSection Trailers(ItemDetail detail)
    {
        var cards = detail.Trailers.Select(card => new RustGridItem(card.Key, card.Title, card.Title, card.ThumbnailUrl?.ToString(),
            null, false, null, Array.Empty<RustGridBadge>())).ToList();
        return new("Trailers & More", Count(cards.Count), "wide", cards, Array.Empty<string>());
    }

    /// <summary>
    /// Where a focused card is now, as (section, column) of <paramref name="sections"/>, whose kinds are
    /// <paramref name="kinds"/>: the card is kept by its section's kind, since sections arrive one by one and a row
    /// that arrives late (the collections row) is put before others (Related). Null when its section isn't there (yet)
    /// or has fewer cards.
    /// </summary>
    public static (int Section, int Column)? FocusOf(IReadOnlyList<string> kinds, IReadOnlyList<RustDetailSection> sections,
        (string Kind, int Column)? card)
    {
        if (card is not { } focus) return null;
        var section = -1;
        for (var i = 0; i < kinds.Count; i++)
            if (kinds[i] == focus.Kind) { section = i; break; }
        return section >= 0 && section < sections.Count && focus.Column >= 0 && focus.Column < sections[section].Stops
            ? (section, focus.Column) : null;
    }

    /// <summary>The Details facts (DetailPage's DetailsSection: "Details", label and value rows).</summary>
    public static RustDetailSection Facts(ItemDetail detail) =>
        new("Details", null, "facts", Array.Empty<RustGridItem>(), Array.Empty<string>(), detail.Details);

    private static string Count(int count) => count.ToString(System.Globalization.CultureInfo.CurrentCulture);

    /// <summary>A poster section of media cards (Related).</summary>
    public static RustDetailSection Posters(string title, IReadOnlyList<MediaCard> cards,
        Func<MediaCard, IReadOnlyList<RustGridBadge>> badges) =>
        new(title, null, "poster", cards.Select(card => RustLandingItems.Item(card, badges(card))).ToList(), Array.Empty<string>());

    /// <summary>`{"badge_style", "hero", "actions", "sections"}`, as `bale_ui_detail_set` reads it.</summary>
    public static string Json(RustLandingHero hero, IReadOnlyList<RustDetailAction> actions, IReadOnlyList<RustDetailSection> sections,
        CardOverlayMetrics? metrics, CardOverlayPreset preset)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WritePropertyName("hero");
            RustLandingItems.WriteHero(json, hero);
            json.WriteStartArray("actions");
            foreach (var action in actions)
            {
                json.WriteStartObject();
                json.WriteString("kind", action.Kind);
                json.WriteString("label", action.Label);
                if (action.Detail is { } detail) json.WriteString("detail", detail);
                else json.WriteNull("detail");
                if (action.Progress is { } progress) json.WriteNumber("progress", progress);
                else json.WriteNull("progress");
                json.WriteBoolean("on", action.On);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("sections");
            foreach (var section in sections.Where(section => section.Stops > 0))
            {
                json.WriteStartObject();
                json.WriteString("title", section.Title);
                if (section.Count is { } count) json.WriteString("count", count);
                else json.WriteNull("count");
                json.WriteString("shape", section.Shape);
                json.WriteStartArray("cards");
                for (var i = 0; i < section.Cards.Count; i++)
                {
                    json.WriteStartObject();
                    RustGridItems.WriteItem(json, section.Cards[i]);
                    if (i < section.Roles.Count) json.WriteString("role", section.Roles[i]);
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                if (section.Facts is { } facts)
                {
                    json.WriteStartArray("facts");
                    foreach (var fact in facts)
                    {
                        json.WriteStartObject();
                        json.WriteString("label", fact.Label);
                        json.WriteString("value", fact.Value);
                        json.WriteEndObject();
                    }
                    json.WriteEndArray();
                }
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }
}
