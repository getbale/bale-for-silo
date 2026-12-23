using System.Text;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Settings;

namespace Bale.Core.Browse;

/// <summary>One button of the Rust Detail page's action row (ui-pages.md B.1 "Action row").</summary>
/// <param name="Kind">play, restart, trailer, watchlist or more; Request Detail: request, requesting, request-again, open,
/// status, cancel or follow.</param>
/// <param name="Detail">Resume's time left, after the label.</param>
/// <param name="Progress">Resume's watched share (0 to 1), the tint in the white button.</param>
/// <param name="On">Watchlist: the title is on the list (the check icon); follow: the viewer follows it (bell-off).</param>
public sealed record RustDetailAction(string Kind, string Label, string? Detail = null, double? Progress = null, bool On = false)
{
    /// <summary>The status pill's icon (Request Detail: clock, download or info); null for the other actions.</summary>
    public string? Icon { get; init; }
}

/// <summary>A section of the Rust Detail page: cast circles, poster or wide cards, or the Details facts.</summary>
/// <param name="Shape">cast, poster, wide or facts.</param>
/// <param name="Roles">A cast card's role under its name, by card; empty for other shapes.</param>
/// <param name="Facts">The facts block's rows (shape facts; no cards): one focus stop.</param>
/// <summary>A title-art card's keys: the logo, and the background blurred under it (null: the card's rest fill).</summary>
public sealed record RustTitleArt(string Logo, string? Background);

public sealed record RustDetailSection(string Title, string? Count, string Shape, IReadOnlyList<RustGridItem> Cards,
    IReadOnlyList<string> Roles, IReadOnlyList<DetailFact>? Facts = null)
{
    /// <summary>Its focus stops: the cards, or the facts block as one.</summary>
    public int Stops => Shape == "facts" ? (Facts is { Count: > 0 } ? 1 : 0) : Cards.Count;

    /// <summary>
    /// Each card's title art when it has no picture (the episodes): the series' logo over its wide art or poster
    /// (ui-components.md "Wide card art"); null entries, or empty, for none.
    /// </summary>
    public IReadOnlyList<RustTitleArt?> TitleArt { get; init; } = [];

    /// <summary>The episodes' season tabs (in place of the heading); empty for other sections.</summary>
    public IReadOnlyList<RustSeasonTab> Tabs { get; init; } = [];

    /// <summary>Each card's season tab (the episodes); empty for other sections.</summary>
    public IReadOnlyList<int> Seasons { get; init; } = [];

    /// <summary>The selected season tab.</summary>
    public int Selected { get; init; }

    /// <summary>Skeleton cards before the first card and after the last: a neighbouring season still loading (PM-Series-6).</summary>
    public (int Before, int After) Skeletons { get; init; }

    /// <summary>The visible slot <see cref="Remember"/> is put in, once (a picked season: 0).</summary>
    public int? RememberSlot { get; init; }

    /// <summary>The card the rail rests on and focus comes back to.</summary>
    public int? Remember { get; init; }

    /// <summary>The last card is the Explore all card (a collection's preview).</summary>
    public bool EndsWithExploreAll { get; init; }

    /// <summary>Every card carries the play sign (the trailers; ui-components.md "Play sign").</summary>
    public bool PlaySign { get; init; }

    /// <summary>What the row is (cast, related): bale_ui knows it by this when a late row moves it. Null: by its place.</summary>
    public string? Kind { get; init; }

    /// <summary>Sent to bale_ui: it has stops, or season tabs (a season still loading).</summary>
    public bool Shown => Stops > 0 || Tabs.Count > 0;
}

/// <summary>
/// A season tab: its name, the count shown while focused, a started season's watched share, and the count as Narrator
/// says it ("4 episodes left").
/// </summary>
public sealed record RustSeasonTab(string Name, string Count, double Watched, string AccessibleCount);

/// <summary>
/// The JSON of bale_ui.dll's Detail page (native/bale-ui-ffi, `bale_ui_detail_set`; debug switch rust-detail): the
/// hero, the action row and the sections, from the same <see cref="ItemDetail"/> DetailPage shows. Picture keys are the
/// artwork URLs themselves.
/// </summary>
public static class RustDetailItems
{
    /// <summary>
    /// The hero as CompactHeroLayer.ShowDetail shows a title: its facts, scores, synopsis and credit; with
    /// <paramref name="episode"/>, ShowEditorial's episode text (its scores are the caller's: the episode's own, else none).
    /// <paramref name="credit"/>: the credit that leads <paramref name="details"/>; it gives way to the playback parts.
    /// </summary>
    public static RustLandingHero Hero(ItemDetail detail, string details, EpisodeCard? episode = null, string? credit = null)
    {
        var (title, subtitle) = DetailTitle.Split(detail.Title);
        var metadata = HeroMetadata.FromDetail(detail);
        return new(
            title.ToUpperInvariant(),
            detail.LogoUrl?.ToString(),
            detail.BackdropUrl?.ToString(),
            RustLandingItems.MetadataTexts(metadata),
            RustLandingItems.Ratings(metadata),
            episode?.HeroSynopsis
                ?? (detail.Type == "episode" ? HeroMetadata.EpisodeSynopsis(detail.Subtitle, detail.Overview) : detail.Overview) ?? string.Empty,
            details,
            subtitle?.ToUpperInvariant() ?? string.Empty,
            RustLandingItems.CreditPart(credit));
    }

    /// <summary>
    /// DetailPage.LayoutV2's row for a title: Play (Resume with its time left and tint), Start Over when there is a
    /// position, Trailer when there is one, Watchlist and More. A series plays <paramref name="episode"/> ("Play S01E02").
    /// An item that can't play yet (<see cref="Playability"/>: audiobooks) shows the coming-soon pill instead of Play and
    /// Start Over, and no Trailer.
    /// </summary>
    public static IReadOnlyList<RustDetailAction> Actions(ItemDetail detail, bool hasTrailer, EpisodeCard? episode = null,
        ItemDetail? episodeDetail = null, PlaybackSelection? selection = null)
    {
        if (!Playability.CanPlay(detail.Type))
        {
            // ui-pages B.1 "Audiobooks: coming soon" (decisions #41): one white pill in Play's place, then Watchlist and More.
            return
            [
                new("coming-soon", Playability.ComingSoonLabel),
                new("watchlist", "Watchlist", On: detail.Flags.InWatchlist),
                new("more", "More"),
            ];
        }
        var resume = PlayLabel.ResumeFor(detail, episode, episodeDetail, selection);
        var presentation = LayoutV2Editorial.Resume(resume, detail.PlaysEpisodes ? episode?.DurationSeconds : detail.DurationSeconds);
        var actions = new List<RustDetailAction>
        {
            new("play", detail.PlaysEpisodes ? PlayLabel.ForResume(detail, episode, resume) : resume is > 0 ? "Resume" : "Play",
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

    /// <summary>
    /// DetailPage.ShowSupportingSections: Trailers &amp; More as wide cards with the play sign, keyed by the trailer's key,
    /// with its count.
    /// </summary>
    public static RustDetailSection Trailers(ItemDetail detail)
    {
        var cards = detail.Trailers.Select(card => new RustGridItem(card.Key, card.Title, card.Title, card.ThumbnailUrl?.ToString(),
            null, false, null, Array.Empty<RustGridBadge>())).ToList();
        return new("Trailers & More", Count(cards.Count), "wide", cards, Array.Empty<string>()) { PlaySign = true };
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

    /// <summary>
    /// Where the button that had focus is now: found by its kind, since the buttons come and go (Start Over). One that is
    /// gone gives way to the first, Play. Null when no button had focus.
    /// </summary>
    public static int? ActionOf(IReadOnlyList<RustDetailAction> actions, string? kind)
    {
        if (kind is null || actions.Count == 0) return null;
        for (var i = 0; i < actions.Count; i++)
            if (actions[i].Kind == kind) return i;
        return 0;
    }

    /// <summary>The Details facts (DetailPage's DetailsSection: "Details", label and value rows).</summary>
    public static RustDetailSection Facts(ItemDetail detail) =>
        new("Details", null, "facts", Array.Empty<RustGridItem>(), Array.Empty<string>(), detail.Details);

    /// <summary>DetailPage's season tabs: the season's title, SeasonTabPresentation's count and shade.</summary>
    public static IReadOnlyList<RustSeasonTab> SeasonTabs(IReadOnlyList<SeasonChoice> seasons) =>
        seasons.Select(season =>
        {
            var tab = SeasonTabPresentation.For(season);
            return new RustSeasonTab(season.Title, tab.CountLabel, tab.WatchedFraction, tab.AccessibleCount);
        }).ToList();

    /// <summary>
    /// The episode rail (PM-Series-3): the loaded seasons' episodes back to back, each card's caption as DetailPage's
    /// LayoutV2 EpisodeView ("3  Title", "3–4  Title" for a folded file), its art the still (EpisodeCard.RailArtwork's
    /// spoiler rule), else title art (the series' logo over its blurred wide art or poster), else the series' wide art; with
    /// title art off, that wide art blurred and dimmed with no logo, else the empty card.
    /// </summary>
    public static RustDetailSection Episodes(IReadOnlyList<RustSeasonTab> tabs, IReadOnlyList<(int Season, EpisodeCard Episode)> episodes,
        int selected, int? remember, ItemDetail series, bool showTitleArt, EpisodeImagePreference images)
    {
        var cards = episodes.Select(entry =>
        {
            var episode = entry.Episode;
            var caption = episode.EpisodeNumber > 0
                ? $"{episode.EpisodeNumber}{(episode.LastEpisodeNumber > episode.EpisodeNumber ? $"\u2013{episode.LastEpisodeNumber}" : "")}  {episode.Title}"
                : episode.Caption;
            var art = episode.RailArtwork(series, showTitleArt, images);
            var picture = art switch
            {
                { Kind: CalendarArtwork.ArtKind.Still } still => still.Url,
                { Kind: CalendarArtwork.ArtKind.Logo or CalendarArtwork.ArtKind.BlurredWide } => null,
                // Title art on but no logo: the series' wide art as before; title art off without wide art: empty.
                null when showTitleArt => series.EpisodeRailBackdropUrl,
                _ => null,
            };
            return new RustGridItem(episode.ContentId, caption, caption, picture?.ToString(), episode.Progress, episode.Played, null,
                Array.Empty<RustGridBadge>());
        }).ToList();
        var titleArt = episodes.Select(entry => TitleArt(entry.Episode.RailArtwork(series, showTitleArt, images))).ToList();
        return new RustDetailSection("Episodes", null, "wide", cards, Array.Empty<string>())
        {
            Tabs = tabs,
            Seasons = episodes.Select(entry => entry.Season).ToList(),
            TitleArt = titleArt,
            Selected = selected,
            Remember = remember,
            Kind = "episodes",
        };
    }

    /// <summary>
    /// Steps 2–4 of the episode rail's art: the logo over the series' wide art, else over its poster, else on the rest
    /// fill; with title art off, the wide art blurred and dimmed with no logo (Logo empty); null for a still or none.
    /// </summary>
    internal static RustTitleArt? TitleArt(CalendarArtwork.CardArt? art) => art switch
    {
        { Kind: CalendarArtwork.ArtKind.Logo } logo => new(logo.Url.ToString(), (logo.WideBackgroundUrl ?? logo.PosterUrl)?.ToString()),
        // No logo ("" for none): the wide art alone, blurred and dimmed as under a logo.
        { Kind: CalendarArtwork.ArtKind.BlurredWide } wide => new(string.Empty, wide.Url.ToString()),
        _ => null,
    };

    private static string Count(int count) => count.ToString(System.Globalization.CultureInfo.CurrentCulture);

    /// <summary>A poster section of media cards (Related).</summary>
    public static RustDetailSection Posters(string title, IReadOnlyList<MediaCard> cards,
        Func<MediaCard, IReadOnlyList<RustGridBadge>> badges) =>
        new(title, null, "poster", cards.Select(card => RustLandingItems.Item(card, badges(card))).ToList(), Array.Empty<string>());

    /// <summary>
    /// The collections row (ui-pages.md B.1): one collection's other titles, ended by the Explore all card that opens
    /// it; or "Also in" with a card for every collection.
    /// </summary>
    private static RustDetailSection Collections(ItemCollectionsRow row, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var section = Posters(row.Title, row.Cards, badges);
        if (!row.IsPreview) return section;
        var explore = new RustGridItem(ItemCollectionsRow.ExploreAllKey, "Explore all", "Explore all", null, null, false, null,
            Array.Empty<RustGridBadge>());
        return section with { Cards = [.. section.Cards, explore], EndsWithExploreAll = true };
    }

    /// <summary>
    /// The supporting rows under a title, each with its kind, in the page's order (ui-pages.md B.1): a series has its
    /// collections after the cast, every other title after the trailers. A row without cards is among them: the page
    /// leaves it out (<see cref="RustDetailSection.Shown"/>).
    /// </summary>
    public static IReadOnlyList<(string Kind, RustDetailSection Section)> Supporting(ItemDetail detail, ItemCollectionsRow? collections,
        IReadOnlyList<MediaCard> similar, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var rows = new List<(string Kind, RustDetailSection Section)> { ("cast", Cast(detail)), ("trailers", Trailers(detail)) };
        if (collections is not null) rows.Insert(detail.IsSeries ? 1 : 2, ("collections", Collections(collections, badges)));
        rows.Add(("related", Posters(detail.SimilarTitle, similar, badges)));
        // Last, under the rows: a large block, which scrolls the page.
        rows.Add(("details", Facts(detail)));
        return rows.Select(row => (row.Kind, row.Section with { Kind = row.Kind })).ToList();
    }

    /// <summary>`{"badge_style", "hero", "actions", "sections"}`, as `bale_ui_detail_set` reads it.</summary>
    public static string Json(RustLandingHero hero, IReadOnlyList<RustDetailAction> actions, IReadOnlyList<RustDetailSection> sections,
        CardOverlayMetrics? metrics, CardOverlayPreset preset, Func<string, string>? pictureKey = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WritePropertyName("hero");
            RustLandingItems.WriteHero(json, hero, pictureKey);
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
                if (action.Icon is { } icon) json.WriteString("icon", icon);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("sections");
            foreach (var section in sections.Where(section => section.Shown))
            {
                json.WriteStartObject();
                if (section.Kind is { } kind) json.WriteString("kind", kind);
                json.WriteString("title", section.Title);
                if (section.Count is { } count) json.WriteString("count", count);
                else json.WriteNull("count");
                json.WriteString("shape", section.Shape);
                if (section.PlaySign) json.WriteBoolean("play_sign", true);
                json.WriteStartArray("cards");
                for (var i = 0; i < section.Cards.Count; i++)
                {
                    json.WriteStartObject();
                    RustGridItems.WriteItem(json, section.Cards[i], pictureKey);
                    if (i < section.Roles.Count) json.WriteString("role", section.Roles[i]);
                    if (i < section.Seasons.Count) json.WriteNumber("season", section.Seasons[i]);
                    if (section.EndsWithExploreAll && i == section.Cards.Count - 1) json.WriteBoolean("explore", true);
                    if (i < section.TitleArt.Count && section.TitleArt[i] is { } art)
                    {
                        json.WriteStartObject("title_art");
                        json.WriteString("logo", art.Logo.Length == 0 ? string.Empty : pictureKey?.Invoke(art.Logo) ?? art.Logo);
                        if (art.Background is { } background) json.WriteString("background", pictureKey?.Invoke(background) ?? background);
                        json.WriteEndObject();
                    }
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                if (section.Tabs.Count > 0)
                {
                    json.WriteStartArray("tabs");
                    foreach (var tab in section.Tabs)
                    {
                        json.WriteStartObject();
                        json.WriteString("name", tab.Name);
                        json.WriteString("count", tab.Count);
                        json.WriteString("accessible_count", tab.AccessibleCount);
                        json.WriteNumber("watched", tab.Watched);
                        json.WriteEndObject();
                    }
                    json.WriteEndArray();
                    json.WriteNumber("selected", section.Selected);
                }
                if (section.Remember is { } remember) json.WriteNumber("remember", remember);
                if (section.RememberSlot is { } slot) json.WriteNumber("remember_slot", slot);
                if (section.Skeletons.Before > 0) json.WriteNumber("skeletons_before", section.Skeletons.Before);
                if (section.Skeletons.After > 0) json.WriteNumber("skeletons_after", section.Skeletons.After);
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
