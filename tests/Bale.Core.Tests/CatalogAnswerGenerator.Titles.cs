using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

// Titles, for TitleFeedTests.
internal sealed partial class CatalogAnswerGenerator
{
    private static readonly string[] People =
        ["A. Actor", " A. Actor ", "a. actor", "B", "É. Ö", "E\u0301. Ö", "\U0001F600 C", "nul\0d", "", " ", "\u00a0", "D", "E", "F", "日本 語"];

    private static readonly string[] Jobs =
        ["Director", "director", "Co-Director", "Writer", "Screenplay", "Story Editor", "TELEPLAY", "Producer", "", " Director ", "dırector", "ſtory"];

    private static readonly string[] Kinds =
        ["trailer", "teaser", "behind_the_scenes", "Behind-The-Scenes", "DELETED_SCENE", "deleted-scene", "making of", "o'neil's cut", "ǆ_ßtraße-İ", "", " ", "_"];

    /// <summary>Not what .NET reads as a date in another notation: the server never writes one, and Rust takes it for none.</summary>
    private static readonly string[] Dates =
        ["2024-02-29", "1999-12-31", "0001-01-01", "9999-12-31", "2023-02-29", "2024-13-01", "2024-00-10", "0000-01-01", "10000-01-01", "", " ", "x"];

    /// <summary>Words of a title: those of a card, and one with a character no text of C has.</summary>
    private string Words() => Chance(5) ? "nul\0 " + Text() : Text();

    /// <summary>
    /// The server's detail of a title, with its files. Not of another type, because the generated client then makes an empty
    /// object or list where Rust sees nothing: the list of ratings, the subtitle track, and entries of a list.
    /// </summary>
    public string Title()
    {
        var title = new JsonObject { ["unknown_field"] = new JsonArray(1, "x", null, new JsonObject()) };
        Set(title, "content_id", 95, () => Pick("m", "e", "", " ", "日本"));
        Set(title, "type", 97, () => Pick("movie", "series", "series", "episode", "episode", "season", "extra", Pick(Types), Pick(Kinds)));
        foreach (var name in new[] { "title", "overview", "tagline", "series_title" }) Set(title, name, 80, () => Words());
        Set(title, "series_id", 70, () => Pick("s1", "e", "", " s1 "));
        Set(title, "play_content_id", 40, () => Pick("p1", "", " "));
        foreach (var name in new[] { "season_number", "episode_number", "play_season_number", "season_count", "year", "runtime" })
            Set(title, name, 75, () => Pick(Integers));
        foreach (var name in new[] { "duration_seconds", "rating_imdb", "rating_tmdb" }) Set(title, name, 60, () => Pick(Doubles));
        foreach (var name in new[] { "poster_url", "backdrop_url", "logo_url", "series_poster_url", "series_backdrop_url" }) Set(title, name, 70, () => Url());
        foreach (var name in new[] { "air_date", "release_date", "first_air_date", "last_air_date" }) Set(title, name, 70, () => Pick(Dates));
        Set(title, "content_rating", 70, () => Pick("PG-13", " tv-ma ", "", " ", "ſé"));
        Set(title, "genres", 80, () => TextArray("Drama", "Sci-Fi & Fantasy", " ", "", "Crime", " Padded "));
        if (Chance(5)) title["genres"] = new JsonArray(null, 5, "Drama", new JsonObject());
        foreach (var name in new[] { "studios", "networks", "countries" }) Set(title, name, 60, () => TextArray("A24", " ", "", " Studio ", "HBO", "A24"));
        if (Chance(50)) title["ratings"] = Chance(10) ? null : Entries(4, Rating);
        Set(title, "cast", 85, () => Entries(8, Cast));
        Set(title, "crew", 85, () => Entries(8, Crew));
        Set(title, "extras", 60, () => Entries(4, Extra));
        Set(title, "videos", 60, () => Entries(5, Video));
        Set(title, "overlay_summary", 80, Overlay);
        Set(title, "user_state", 70, UserState);
        Set(title, "user_data", 80, WatchState);
        Set(title, "effective_subtitle_language", 50, () => Pick("fr", "", "pt-BR"));
        Set(title, "effective_subtitle_mode", 50, () => Pick("always", "off", ""));
        if (Chance(50)) SetFlag(title, "effective_show_forced_subtitles", 80);
        if (Chance(50)) title["effective_subtitle_track_signature"] = Chance(10) ? null : Track();
        Set(title, "versions", 80, () => Entries(3, Version));
        Set(title, "playback_variants", 60, () => Entries(2, Variant));
        return Written(title);
    }

    /// <summary>A series' seasons.</summary>
    public string Seasons()
    {
        var answer = new JsonObject();
        Set(answer, "items", 97, () => Entries(8, () =>
        {
            var season = new JsonObject();
            Set(season, "content_id", 90, () => Pick("s1", "s2", "S1", "é", "", " ", "\U0001F600"));
            Set(season, "season_number", 95, () => Chance(80) ? Pick(0L, 1L, 2L, 3L) : Pick(Integers));
            Set(season, "episode_count", 90, () => Chance(80) ? Pick(0L, 1L, 2L, 5L, 13L) : Pick(Integers));
            if (Chance(50)) SetFlag(season, "is_specials", 80);
            Set(season, "title", 50, () => Text());
            Set(season, "user_data", 85, WatchState);
            return season;
        }));
        return Written(answer);
    }

    /// <summary>A season's episodes.</summary>
    public string Episodes()
    {
        var answer = new JsonObject();
        Set(answer, "items", 97, () => Entries(8, () =>
        {
            var episode = new JsonObject();
            Set(episode, "content_id", 92, () => Pick("e1", "e2", "", " ", "日本"));
            foreach (var name in new[] { "season_number", "episode_number", "episode_number_end", "runtime" })
                Set(episode, name, 80, () => Chance(50) ? Pick(1L, 2L, 3L) : Pick(Integers));
            foreach (var name in new[] { "title", "overview" }) Set(episode, name, 85, () => Words());
            Set(episode, "still_url", 80, () => Url());
            Set(episode, "air_date", 80, () => Pick(Dates));
            Set(episode, "user_data", 80, WatchState);
            Set(episode, "spanned_episodes", 50, () => Entries(3, () =>
            {
                var spanned = new JsonObject();
                Set(spanned, "content_id", 90, () => Pick("e2", "e3", "", " "));
                Set(spanned, "episode_number", 90, () => Pick(Integers));
                foreach (var name in new[] { "title", "overview" }) Set(spanned, name, 80, () => Words());
                return spanned;
            }));
            return episode;
        }));
        return Written(answer);
    }

    /// <summary>The titles like another.</summary>
    public string Similar()
    {
        var answer = new JsonObject();
        Set(answer, "items", 97, () => Items());
        return Written(answer);
    }

    /// <summary>
    /// The collections that hold a title, often one, and titles of it. Neither list through Set: the generated client makes an
    /// empty list of a value that is none, where Rust sees nothing.
    /// </summary>
    public string ItemCollections()
    {
        var answer = new JsonObject();
        if (Chance(97)) answer["items"] = Chance(97) ? Entries(Pick(1, 2, 6), HoldingCollection) : null;
        if (Chance(97)) answer["preview_items"] = Chance(97) ? Items() : null;
        return Written(answer);

        JsonObject HoldingCollection()
        {
            var collection = Collection();
            // Another profile's, which few of the random ones are.
            if (Chance(20)) (collection["source"], collection["creator_profile_id"]) = ("user", "other");
            return collection;
        }
    }

    /// <summary>The viewer's libraries, among them those of <see cref="Collection"/>.</summary>
    public string Libraries()
    {
        var answer = new JsonObject();
        Set(answer, "items", 97, () => Entries(8, () =>
        {
            var library = new JsonObject();
            Set(library, "id", 95, () => Pick("1", "2", "7", "007", "9223372036854775807", "", " "));
            Set(library, "type", 95, () => Pick("movies", "series", "mixed", " Shows ", "ebooks", " COMICS ", "audiobooks", ""));
            return library;
        }));
        return Written(answer);
    }

    /// <summary>The household's profiles, among them those of <see cref="Collection"/>.</summary>
    public string Profiles()
    {
        var answer = new JsonObject();
        Set(answer, "items", 97, () => Entries(4, () =>
        {
            var profile = new JsonObject();
            Set(profile, "id", 95, () => Pick("me", "other", "other", "third", "", " "));
            Set(profile, "name", 95, () => Words());
            return profile;
        }));
        return Written(answer);
    }

    private JsonArray Entries(int most, Func<JsonObject> entry) => new(Enumerable.Range(0, rng.Next(0, most + 1)).Select(_ => (JsonNode)entry()).ToArray());

    private JsonObject Rating()
    {
        var rating = new JsonObject();
        Set(rating, "source", 90, () => Pick("imdb", "tmdb", "rt_critic", ""));
        Set(rating, "name", 90, () => Pick("IMDb", " TMDB ", "", " "));
        Set(rating, "display", 90, () => Pick("8.3", "95%", "", " ", " 7 "));
        return rating;
    }

    private JsonObject Cast()
    {
        var credit = new JsonObject();
        Set(credit, "name", 92, () => Pick(People));
        Set(credit, "character", 80, () => Pick("One|Two", " | Three ", "|", "", "Four", "nul\0|x", " Five \t"));
        Set(credit, "order", 80, () => Pick(Integers));
        Set(credit, "person_id", 80, () => Pick("7", " 8 ", "", " "));
        Set(credit, "photo_url", 60, () => Url());
        return credit;
    }

    private JsonObject Crew()
    {
        var credit = new JsonObject();
        Set(credit, "name", 92, () => Pick(People));
        Set(credit, "job", 92, () => Pick(Jobs));
        return credit;
    }

    private JsonObject Extra()
    {
        var extra = new JsonObject();
        Set(extra, "content_id", 92, () => Pick("x1", "x2", "", "same"));
        Set(extra, "file_id", 80, () => Pick(Integers));
        Set(extra, "title", 60, () => Words());
        Set(extra, "kind", 80, () => Pick(Kinds));
        Set(extra, "duration_seconds", 80, () => Pick(Integers));
        Set(extra, "still_url", 60, () => Url());
        return extra;
    }

    private JsonObject Video()
    {
        var video = new JsonObject();
        Set(video, "site", 95, () => Pick("YouTube", "youtube", "YOUTUBE", "vimeo", "", " youtube"));
        Set(video, "site_key", 95, () => Pick("same", "a b/c?d=é&%41", "-_.~", "", " ", " padded "));
        Set(video, "name", 60, () => Words());
        Set(video, "kind", 80, () => Pick(Kinds));
        return video;
    }

    private JsonObject WatchState()
    {
        var state = new JsonObject();
        if (Chance(70)) SetFlag(state, "played", 80);
        if (Chance(60)) SetFlag(state, "is_in_progress", 80);
        Set(state, "position_seconds", 85, () => Pick(Doubles));
        Set(state, "duration_seconds", 85, () => Pick(Doubles));
        Set(state, "last_file_id", 60, () => Pick("1", "2", ""));
        Set(state, "last_edition_key", 50, () => Pick("extended", ""));
        Set(state, "watched_count", 60, () => Pick(Integers));
        Set(state, "unplayed_count", 60, () => Pick(Integers));
        return state;
    }

    private JsonObject Track()
    {
        var track = new JsonObject();
        foreach (var name in new[] { "source", "language", "codec", "label", "title" }) Set(track, name, 70, () => Pick("eng", "", "srt", Words()));
        foreach (var name in new[] { "forced", "hearing_impaired", "default" })
            if (Chance(60)) SetFlag(track, name, 80);
        return track;
    }

    private JsonObject Version()
    {
        var version = new JsonObject { ["unknown_field"] = 1.5 };
        foreach (var name in new[] { "file_id", "resolution", "codec_video", "container", "edition_key", "edition_raw", "file_name", "presentation_group_key" })
            Set(version, name, 80, () => Pick("1", "2", "2160p", "", Words()));
        foreach (var name in new[] { "bitrate", "duration", "file_size", "effective_audio_track_index", "presentation_part_index", "presentation_part_total" })
            Set(version, name, 60, () => Pick(Integers));
        if (Chance(60)) SetFlag(version, "hdr", 80);
        Set(version, "audio_tracks", 80, () => Entries(3, Track));
        Set(version, "subtitle_tracks", 80, () => Entries(3, Track));
        Set(version, "video_tracks", 80, () => Entries(2, () => new JsonObject { ["width"] = Pick(Integers), ["dv_profile"] = Pick(Integers) }));
        Set(version, "chapters", 60, () => Entries(2, () => new JsonObject { ["title"] = Words(), ["start_seconds"] = Pick(Doubles) }));
        return version;
    }

    private JsonObject Variant()
    {
        var variant = new JsonObject();
        foreach (var name in new[] { "variant_id", "edition_key", "edition_raw", "default_file_id" }) Set(variant, name, 80, () => Pick("1", "2", "", Words()));
        Set(variant, "parts", 90, () => Entries(2, () =>
        {
            var part = new JsonObject { ["part_index"] = Pick(Integers) };
            Set(part, "versions", 90, () => Entries(2, Version));
            return part;
        }));
        return variant;
    }
}
