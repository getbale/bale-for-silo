// The C# originals of a title page's drawing for bale-ui, before the Rust port (docs/rust-port.md, "Page data"), for
// differential tests only: RustDetailItems with its buttons and sections, and what it used of others: PlayLabel.ResumeFor and
// ForResume, LayoutV2Editorial.Resume, EpisodeCard.RailArtwork and HeroSynopsis, RustLandingHero.WithAlert. Left out: where focus
// goes, which Rust says in its own way.
using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Settings;
using static Bale.Core.Tests.Reference.CalendarArtwork;

namespace Bale.Core.Tests.Reference;

/// <summary>One button of the page's action row (ui-pages.md B.1 "Action row").</summary>
/// <param name="Kind">play, coming-soon, restart, trailer, watchlist or more.</param>
/// <param name="Detail">Resume's time left, after the label.</param>
/// <param name="Progress">Resume's watched share (0 to 1), the tint in the white button.</param>
/// <param name="On">Watchlist: the title is on the list (the check icon).</param>
internal sealed record DetailAction(string Kind, string Label, string? Detail = null, double? Progress = null, bool On = false);

/// <summary>A title-art card's keys: the logo, and the background blurred under it (null: the card's rest fill).</summary>
internal sealed record DetailTitleArt(string Logo, string? Background);

/// <summary>A section of the page: cast circles, poster or wide cards, or the Details facts.</summary>
/// <param name="Kind">What the row is (cast, related): bale_ui knows it by this when a late row moves it.</param>
/// <param name="Shape">cast, poster, wide or facts.</param>
internal sealed record DetailSection(string Kind, string Title, string Shape, IReadOnlyList<RustGridItem> Cards)
{
    public string? Count { get; init; }

    /// <summary>A cast card's role under its name, by card; empty for other shapes.</summary>
    public IReadOnlyList<string> Roles { get; init; } = [];

    /// <summary>The facts block's rows (shape facts; no cards): one focus stop.</summary>
    public IReadOnlyList<DetailFact>? Facts { get; init; }

    /// <summary>
    /// Each card's title art when it has no picture (the episodes): the series' logo over its wide art or poster
    /// (ui-components.md "Wide card art"); null entries, or empty, for none.
    /// </summary>
    public IReadOnlyList<DetailTitleArt?> TitleArt { get; init; } = [];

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

    /// <summary>Sent to bale_ui: it has cards or facts, or season tabs (a season still loading).</summary>
    public bool Shown => Cards.Count > 0 || Facts is { Count: > 0 } || Tabs.Count > 0;
}

/// <summary>
/// The JSON of bale-ui's Detail page (native/bale-native, `bale_ui_detail_set`): the hero, the action row and the sections.
/// Picture keys are the artwork URLs themselves.
/// </summary>
internal static class RustDetailItemsReference
{
    /// <summary>
    /// The hero as CompactHeroLayer.ShowDetail shows a title: its facts, scores, synopsis and credit; with
    /// <paramref name="episode"/>, ShowEditorial's episode text (its scores are the caller's: the episode's own, else none).
    /// <paramref name="credit"/>: the credit that leads <paramref name="details"/>; it gives way to the playback parts.
    /// <paramref name="alert"/>: a failed action's message (empty: none) in the details line's place, since the playback parts
    /// leave it no room (ui-pages B.2 item 4).
    /// </summary>
    public static RustLandingHero Hero(ItemDetail detail, string details, EpisodeCard? episode, string? credit, string alert)
    {
        var (title, subtitle) = DetailTitle.Split(detail.Title);
        var metadata = HeroMetadata.FromDetail(detail);
        var hero = new RustLandingHero(
            title.ToUpperInvariant(),
            detail.LogoUrl?.ToString(),
            detail.BackdropUrl?.ToString(),
            RustLandingItemsReference.MetadataTexts(metadata),
            RustLandingItemsReference.Ratings(metadata),
            (episode is not null ? RustLandingItemsReference.EpisodeSynopsis(episode.Title, episode.Overview)
                : detail.Type == "episode" ? RustLandingItemsReference.EpisodeSynopsis(detail.Subtitle, detail.Overview) : detail.Overview) ?? string.Empty,
            details,
            subtitle?.ToUpperInvariant() ?? string.Empty,
            RustLandingItemsReference.CreditPart(credit));
        return alert.Length == 0 ? hero : hero with { Details = string.Empty, Credit = string.Empty, Alert = alert };
    }

    /// <summary>
    /// DetailPage.LayoutV2's row for a title: Play (Resume with its time left and tint), Start Over when there is a
    /// position, Trailer when there is one, Watchlist and More. A series plays <paramref name="episode"/> ("Play S01E02").
    /// An item that can't play yet (<see cref="Playability"/>: audiobooks) shows the coming-soon pill instead of Play and
    /// Start Over, and no Trailer.
    /// </summary>
    public static IReadOnlyList<DetailAction> Actions(ItemDetail detail, bool hasTrailer, EpisodeCard? episode, ItemDetail? episodeDetail,
        PlaybackSelection selection)
    {
        if (!Playability.CanPlay(detail.Type))
        {
            // ui-pages B.1 "Audiobooks: coming soon" (decisions #41): one white pill in Play's place, then Watchlist and More.
            return
            [
                new("coming-soon", "Audiobooks coming soon"),
                new("watchlist", "Watchlist", On: detail.Flags.InWatchlist),
                new("more", "More"),
            ];
        }
        var resume = ResumeFor(detail, episode, episodeDetail, selection);
        var (remaining, fraction) = Resume(resume, detail.PlaysEpisodes ? episode?.DurationSeconds : detail.DurationSeconds);
        var label = resume is > 0 ? "Resume" : "Play";
        if (detail.PlaysEpisodes && episode is not null)
            label += " " + EpisodeCode.Format(detail.IsSeries ? episode.SeasonNumber : null, episode.EpisodeNumber, episode.EpisodeNumberEnd);
        var actions = new List<DetailAction> { new("play", label, remaining, remaining is null ? null : fraction) };
        if (resume is > 0) actions.Add(new("restart", "Start Over"));
        if (hasTrailer) actions.Add(new("trailer", "Trailer"));
        actions.Add(new("watchlist", "Watchlist", On: detail.Flags.InWatchlist));
        actions.Add(new("more", "More"));
        return actions;
    }

    /// <summary>Container progress must never leak into an episode's Play or Start Over (TvItemDetailScreen.HeroActionRow).</summary>
    private static double? ResumeFor(ItemDetail detail, EpisodeCard? episode, ItemDetail? episodeDetail, PlaybackSelection selection)
    {
        var playable = detail.PlaysEpisodes ? episodeDetail : detail;
        // The episode card's own time: marking it watched clears the card, not the detail read earlier.
        var resume = detail.PlaysEpisodes ? episode?.ResumeSeconds : detail.ResumeSeconds;
        return resume is not null && playable is not null && DetailLabels.PlaybackLaunchTracks.StartOverrideFor(playable, selection) == 0 ? null : resume;
    }

    private static (string? Remaining, double Fraction) Resume(double? position, double? duration)
    {
        if (position is not (> 0 and var elapsed) || duration is not (> 0 and var total)
            || !double.IsFinite(elapsed) || !double.IsFinite(total) || elapsed >= total)
            return default;
        return ($"{Math.Max(1, Math.Ceiling((total - elapsed) / 60))} min left", elapsed / total);
    }

    /// <summary>
    /// DetailPage.ShowCast: the server's cast order, at most 24 people (TvCastCrewSection.kt). The count is its full,
    /// loaded list (B.1 "Row headings on Detail"); bale_ui shows it when the row holds more than its slots.
    /// </summary>
    private static DetailSection Cast(ItemDetail detail)
    {
        var members = detail.Cast.Take(24).ToList();
        var cards = members.Select((member, index) => new RustGridItem(member.PersonId ?? $"cast:{index}", member.Name, member.Name,
            member.PhotoUrl?.ToString(), null, false, null, Array.Empty<RustGridBadge>())).ToList();
        return new("cast", "Cast & Crew", "cast", cards)
        {
            Count = Count(cards.Count),
            Roles = members.Select(member => member.Role ?? string.Empty).ToList(),
        };
    }

    /// <summary>
    /// DetailPage.ShowSupportingSections: Trailers &amp; More as wide cards with the play sign, keyed by the trailer's key,
    /// with its count.
    /// </summary>
    private static DetailSection Trailers(ItemDetail detail)
    {
        var cards = detail.Trailers.Select(card => new RustGridItem(card.Key, card.Title, card.Title, card.ThumbnailUrl?.ToString(),
            null, false, null, Array.Empty<RustGridBadge>())).ToList();
        return new("trailers", "Trailers & More", "wide", cards) { Count = Count(cards.Count), PlaySign = true };
    }

    private static string Count(int count) => count.ToString(CultureInfo.CurrentCulture);

    /// <summary>
    /// The episode rail (PM-Series-3): the loaded seasons' episodes back to back, each card's caption as DetailPage's
    /// LayoutV2 EpisodeView ("3  Title", "3–4  Title" for a folded file), its art the still (<see cref="RailArtwork"/>'s
    /// spoiler rule), else title art (the series' logo over its blurred wide art or poster), else the series' wide art; with
    /// title art off, that wide art blurred and dimmed with no logo, else the empty card.
    /// </summary>
    public static DetailSection Episodes(IReadOnlyList<RustSeasonTab> tabs, IReadOnlyList<(int Season, EpisodeReference Episode)> episodes,
        int selected, int? remember, SeriesArtReference series, bool showTitleArt, EpisodeImagePreference images)
    {
        var arts = episodes.Select(entry => RailArtwork(entry.Episode, series, showTitleArt, images)).ToList();
        var cards = episodes.Zip(arts, (entry, art) =>
        {
            var episode = entry.Episode.Card;
            var caption = episode.EpisodeNumber > 0
                ? $"{episode.EpisodeNumber}{(episode.LastEpisodeNumber > episode.EpisodeNumber ? $"\u2013{episode.LastEpisodeNumber}" : "")}  {episode.Title}"
                : episode.Caption;
            var picture = art switch
            {
                { Kind: ArtKind.Still } still => still.Url,
                { Kind: ArtKind.Logo or ArtKind.BlurredWide } => null,
                // Title art on but no logo: the series' wide art as before; title art off without wide art: empty.
                null when showTitleArt => series.Backdrop,
                _ => null,
            };
            return new RustGridItem(episode.ContentId, caption, caption, picture?.ToString(), episode.Progress, episode.Played, null,
                Array.Empty<RustGridBadge>());
        }).ToList();
        return new("episodes", "Episodes", "wide", cards)
        {
            Tabs = tabs,
            Seasons = episodes.Select(entry => entry.Season).ToList(),
            TitleArt = arts.Select(TitleArt).ToList(),
            Selected = selected,
            Remember = remember,
        };
    }

    /// <summary>EpisodeCard.RailArtwork: what an episode's card shows (ui-components "Wide card art").</summary>
    private static CardArt? RailArtwork(EpisodeReference episode, SeriesArtReference series, bool showTitleArt,
        EpisodeImagePreference preference)
    {
        // Android EpisodeSpoilers.isUnwatched treats positive position or an explicit in-progress flag as started.
        bool started = episode.Card.Played || episode.IsInProgress || (episode.PositionSeconds ?? episode.Card.Progress) > 0;
        if (episode.Card.StillUrl is { } still && (preference != EpisodeImagePreference.HideUnwatched || started))
            return new(still, ArtKind.Still);
        if (showTitleArt)
        {
            return series.Logo is { } logo
                ? new(logo, ArtKind.Logo, series.Poster, series.Backdrop)
                : null;
        }
        // Title art off (owner 12-12): step 2 without the logo, the wide art blurred and dimmed; none, the empty card.
        return series.Backdrop is { } wide
            ? new(wide, ArtKind.BlurredWide, null, wide)
            : null;
    }

    /// <summary>
    /// Steps 2–4 of the episode rail's art: the logo over the series' wide art, else over its poster, else on the rest
    /// fill; with title art off, the wide art blurred and dimmed with no logo (Logo empty); null for a still or none.
    /// </summary>
    private static DetailTitleArt? TitleArt(CardArt? art) => art switch
    {
        { Kind: ArtKind.Logo } logo => new(logo.Url.ToString(), (logo.WideBackgroundUrl ?? logo.PosterUrl)?.ToString()),
        // No logo ("" for none): the wide art alone, blurred and dimmed as under a logo.
        { Kind: ArtKind.BlurredWide } wide => new(string.Empty, wide.Url.ToString()),
        _ => null,
    };

    /// <summary>
    /// The collections row (ui-pages.md B.1): one collection's other titles, ended by the Explore all card that opens
    /// it; or "Also in" with a card for every collection.
    /// </summary>
    private static DetailSection Collections(ItemCollectionsRow row, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var section = Posters("collections", row.Title, row.Cards, badges);
        if (!row.IsPreview) return section;
        var explore = new RustGridItem(ItemCollectionsRow.ExploreAllKey, "Explore all", "Explore all", null, null, false, null,
            Array.Empty<RustGridBadge>());
        return section with { Cards = [.. section.Cards, explore], EndsWithExploreAll = true };
    }

    /// <summary>A poster section of media cards.</summary>
    private static DetailSection Posters(string kind, string title, IReadOnlyList<MediaCard> cards,
        Func<MediaCard, IReadOnlyList<RustGridBadge>> badges) =>
        new(kind, title, "poster", cards.Select(card => RustGridItemsReference.Item(card, badges(card))).ToList());

    /// <summary>
    /// The supporting rows under a title, in the page's order (ui-pages.md B.1): a series has its collections after the
    /// cast, every other title after the trailers. A row without cards is among them: the page leaves it out
    /// (<see cref="DetailSection.Shown"/>).
    /// </summary>
    public static IReadOnlyList<DetailSection> Supporting(ItemDetail detail, ItemCollectionsRow? collections,
        IReadOnlyList<MediaCard> similar, Func<MediaCard, IReadOnlyList<RustGridBadge>> badges)
    {
        var rows = new List<DetailSection> { Cast(detail), Trailers(detail) };
        if (collections is not null) rows.Insert(detail.IsSeries ? 1 : 2, Collections(collections, badges));
        rows.Add(Posters("related", detail.IsSeries ? "Recommended Series" : "Related Movies", similar, badges));
        // Last, under the rows: a large block, which scrolls the page.
        rows.Add(new("details", "Details", "facts", []) { Facts = detail.Details });
        return rows;
    }

    /// <summary>`{"badge_style", "hero", "actions", "sections"}`, as `bale_ui_detail_set` reads it.</summary>
    public static string Json(RustLandingHero hero, IReadOnlyList<DetailAction> actions, IReadOnlyList<DetailSection> sections,
        CardOverlayMetrics? metrics, CardOverlayPreset preset, Func<string, string> pictureKey)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            RustGridItems.WriteStyle(json, metrics, preset);
            json.WritePropertyName("hero");
            RustLandingItemsReference.WriteHero(json, hero, pictureKey);
            json.WriteStartArray("actions");
            foreach (var action in actions)
            {
                json.WriteStartObject();
                json.WriteString("kind", action.Kind);
                json.WriteString("label", action.Label);
                json.WriteString("detail", action.Detail);
                if (action.Progress is { } progress) json.WriteNumber("progress", progress);
                else json.WriteNull("progress");
                json.WriteBoolean("on", action.On);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("sections");
            foreach (var section in sections.Where(section => section.Shown)) Write(json, section, pictureKey);
            json.WriteEndArray();
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    private static void Write(Utf8JsonWriter json, DetailSection section, Func<string, string> pictureKey)
    {
        json.WriteStartObject();
        json.WriteString("kind", section.Kind);
        json.WriteString("title", section.Title);
        json.WriteString("count", section.Count);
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
                json.WriteString("logo", art.Logo.Length == 0 ? string.Empty : pictureKey(art.Logo));
                if (art.Background is { } background) json.WriteString("background", pictureKey(background));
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
}
