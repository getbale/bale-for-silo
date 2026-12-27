using System.Globalization;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// What the app hands the pages that run in Rust. The samples are native/bale-app/tests/data's, which the pages' own tests
/// read as well.
/// </summary>
public sealed class AppPageTests
{
    private static JsonNode Samples(string name) => JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", name)))!;

    private static void Same(JsonNode samples, params byte[][] made)
    {
        Assert.Equal(samples.AsArray().Count, made.Length);
        foreach (var (sample, json) in samples.AsArray().Zip(made)) Same(sample!, Encoding.UTF8.GetString(json));
    }

    private static void Same(JsonNode expected, string json) =>
        Assert.True(JsonNode.DeepEquals(expected, JsonNode.Parse(json)), $"expected {expected.ToJsonString()}, got {json}");

    [Fact]
    public void ASourceIsNamedAsThePageReadsIt()
    {
        GridSource[] sources =
        [
            GridSource.History(),
            GridSource.Personal("watchlist"),
            GridSource.Personal("favorites", inline: true, fallback: true),
            GridSource.Section("recent", "Recently Added", null, null, "4"),
            GridSource.Section("recent", "Recently Added", "7", "movie", "7"),
            GridSource.Library("7", "Movies", "movie"),
            GridSource.Library("9", "Music", null),
            GridSource.Collections("7", "Movies", "movie"),
            GridSource.Collection(new CollectionTarget("12", true, "7", null), "Heists", libraryType: "movies"),
        ];
        var samples = Samples("grid-sources.json").AsArray();
        Assert.Equal(samples.Count, sources.Length);
        foreach (var (sample, source) in samples.Zip(sources)) Same(sample!, source.Json);
    }

    [Fact]
    public void ACollectionOnALibrarysPageBelongsToThatLibrary()
    {
        var target = new CollectionTarget("12", false, "7", null);
        Assert.Equal("7", JsonNode.Parse(GridSource.Collection(target, "Heists").Json)!["library_id"]!.GetValue<string>());
        Assert.Equal("9", JsonNode.Parse(GridSource.Collection(target, "Heists", "9", "movie").Json)!["library_id"]!.GetValue<string>());
    }

    [Fact]
    public void TheSameListIsTheSameSource()
    {
        Assert.Equal(GridSource.Personal("watchlist", inline: true), GridSource.Personal("watchlist", inline: true));
        Assert.NotEqual(GridSource.Personal("watchlist", inline: true), GridSource.Personal("favorites", inline: true));
        Assert.NotEqual(GridSource.Personal("watchlist", inline: true), GridSource.Personal("watchlist"));
    }

    /// <summary>host.json's <c>saved</c>.</summary>
    private static SavedServerState Saved
    {
        get
        {
            var server = new SavedServer("aHR0cHM6Ly9jaW5lbWEuZXhhbXBsZQ", "https://cinema.example/", "Cinema", 7, "server");
            var account = new SavedAccount("one", server.Id, "key", Username: "viewer", ProfileCount: 2, AddedAtEpochMs: 5, LastUsedAtEpochMs: 6,
                NeedsSignIn: true);
            return new([server], [account], server.Id, account.Id, []);
        }
    }

    /// <summary>host.json's <c>measured_at_ticks</c>.</summary>
    private const long MeasuredTicks = 639182664000000000;

    [Fact]
    public void WhatHappensIsToldAsThePageReadsIt()
    {
        var numbers = new NumberFormatInfo { NumberGroupSeparator = ",", NumberGroupSizes = [3, 2] };
        var samples = Samples("host.json");
        Same(samples["attach"]!, Encoding.UTF8.GetString(
            AppPage.Attach(true, null, ["imdb", "rt_critic"], 0xFF80C0FF, 0xFF4CAF50, numbers, new DateOnly(2026, 12, 26), audiobooks: true,
                new LocalTime("Europe/Berlin", new[] { (-2209161600L, 53), (1711846800L, 120) }, "h:mm tt", ":", "AM", "PM"),
                new KnownArtwork(3, false, EpisodeImagePreference.HideUnwatched),
                new AppPlayback(new ClientAudioCapabilities(["aac", "eac3"]), "de", new DisplayVersionMatch(1080, []),
                    new SeriesPlaybackReturn("series", "episode", 2) { UnresolvedFinishedEpisodeNumber = 7 },
                    new PlayerTrackChoiceReturn("series", Audio: true, Subtitle: false)),
                tomorrow: 1798326000,
                lastViewer: new LastViewer("profile", null, ReadsAccount: true, IsOfferOpen: false),
                new OnThisXbox("Cinema", "http://cinema.example/", "0.2.1", "Bale Test", null, "viewer", OpensLastProfile: true,
                    HardwareDecoding.Above1080p, 150, UsesXboxCaptions: true,
                    new SystemCaptionStyle("#ffff00", 75, 1.5, SystemCaptionFont.ProportionalWithSerifs, SystemCaptionEdge.Uniform),
                    BufferingQualityMode.Ask, "#e5a00d", "#80c0ff", new ServerConnection(null, Offered: true, Metered: false, IsTesting: true)),
                saved: Saved, canGoBack: true, signIn: new(PlaybackTestSupport.Identity, "Cinema"))));
        Same(samples["starts"]!,
            AppPage.GridStart(GridSource.Library("7", "Movies", "movie"), "profile", "{\"sort\":\"title\"}", true),
            AppPage.GridStart(GridSource.History(), null, null, false),
            AppPage.PersonStart("9"),
            AppPage.SearchStart(),
            AppPage.CalendarStart("trending", CultureInfo.GetCultureInfo("zh-Hant-TW")),
            AppPage.HomeStart("profile"),
            AppPage.HomeStart(""),
            AppPage.RecommendedStart("7", "Movies", "movie"),
            AppPage.ForYouStart(),
            AppPage.RequestsStart(3, sample: false),
            AppPage.RequestTitleStart(3, "movie", 7),
            AppPage.TitleStart("series", "series", 2, "episode", "7"),
            AppPage.ProfilesStart(adds: true),
            AppPage.ProfileEditorStart("viewer"),
            AppPage.ProfileEditorStart(null, sample: true),
            AppPage.ProfilePictureStart(),
            AppPage.SettingsStart(),
            AppPage.HomeSectionsStart(),
            AppPage.AccountsStart(),
            AppPage.ChangeAccountStart(),
            AppPage.SignInStart(SignInReason.Expired),
            AppPage.SignInStart(SignInReason.Address, SignInSample.Nearby));
        // Late on the 17th in UTC is the 18th where the viewer is.
        var east = TimeZoneInfo.CreateCustomTimeZone("east", TimeSpan.FromHours(9), null, null);
        var now = new DateTimeOffset(2026, 12, 26, 20, 0, 0, TimeSpan.Zero);
        var connection = new ConnectionStateV2
        {
            Probe = new(48000, LowerBound: true, new DateTimeOffset(MeasuredTicks, TimeSpan.Zero), "wifi"),
            PlaybackSample = new(52000, default),
            LearnedLimit = new(44000, new DateTimeOffset(2026, 10, 17, 20, 0, 0, TimeSpan.Zero), null),
            AutoBudgetKbps = 35000,
        };
        var cinema = new Uri("https://cinema.example/");
        Same(samples["told"]!,
            AppPage.Told("flags", json => AppPage.WriteFlags(json, new PageFlags("title", true, false, true, false))),
            AppPage.Told("restore", json => json.WriteString("content_id", "title")),
            AppPage.Told("left"),
            AppPage.Told("menu_back"),
            AppPage.Told("menu_left"),
            AppPage.Told("field_text", json => json.WriteString("text", "a film ")),
            AppPage.Told("reenter", json => json.WriteBoolean("fallback", true)),
            AppPage.Told("reenter"),
            AppPage.Told("entered"),
            AppPage.Told("restore_focus"),
            AppPage.Told("over_shell_failed"),
            AppPage.Told("confirmed"),
            AppPage.Told("dismissed"),
            AppPage.Told("card_menu_opened"),
            AppPage.Told("card_chosen", json => AppPage.WriteCardChosen(json, CardAction.RemoveFromHome)),
            AppPage.Told("warning_retry"),
            AppPage.Told("day", json => AppPage.WriteDay(json, "2026-11-02T03:00:00Z", TimeZoneInfo.Utc, CultureInfo.GetCultureInfo("en-US"))),
            AppPage.Told("day", json => AppPage.WriteDay(json, "soon", TimeZoneInfo.Utc, CultureInfo.GetCultureInfo("en-US"))),
            AppPage.Told("display", json => AppPage.WriteDisplay(json, new DisplayVersionMatch(1080, []))),
            AppPage.Told("display", json => AppPage.WriteDisplay(json, null)),
            AppPage.Told("link", json => json.WriteBoolean("opened", true)),
            AppPage.Told("play_failed"),
            AppPage.Told("card_watched", json => json.WriteString("content_id", "title")),
            AppPage.Told("pick_file", json => json.WriteString("file", "file")),
            AppPage.Told("play", json => json.WriteNumber("start", 12.5)),
            AppPage.Told("play", json => json.WriteNull("start")),
            AppPage.Told("account", json => json.WriteString("username", "account")),
            AppPage.Told("account", json => json.WriteString("username", (string?)null)),
            AppPage.Told("pin", json => json.WriteString("digits", "1234")),
            AppPage.Told("pin_left"),
            AppPage.Told("signing_out"),
            AppPage.Told("stays"),
            AppPage.Told("setting_kept", json => AppPage.WriteSettingKept(json, "uses_xbox_captions", isKept: false, "true")),
            AppPage.Told("setting_kept", json => AppPage.WriteSettingKept(json, "accent", isKept: true, null)),
            AppPage.Told("caption_style", json => AppPage.WriteCaptionStyle(json, "style",
                new(Font: SystemCaptionFont.Casual, Edge: SystemCaptionEdge.Raised, BackgroundColor: "#000000", BackgroundOpacity: 0))),
            AppPage.Told("caption_style", json => AppPage.WriteCaptionStyle(json, "style", null)),
            AppPage.Told("connection", json => AppPage.WriteConnection(json, new(connection, Offered: true, Metered: false, IsTesting: false), east)),
            AppPage.Told("speed_tested", json => AppPage.WriteSpeedTested(json, new(ConnectionSpeedNoticeKind.TryAgain, now.AddSeconds(30)), now)),
            AppPage.Told("speed_tested", json => AppPage.WriteSpeedTested(json, null, now)),
            AppPage.Told("learned_limit_reset", json => json.WriteBoolean("is_done", true)),
            AppPage.Told("alternative"),
            AppPage.Told("saved", json => BaleCoreConnection.WriteStateMembers(json, new([], [], null, null, []))),
            AppPage.Told("accounts_changed", json => json.WriteBoolean("is_done", true)),
            AppPage.Told("servers_found", json => AppPage.WriteServersFound(json, [new("first", "Cinema", cinema)])),
            AppPage.Told("server_ready", json => AppPage.WriteServerReady(json, cinema, name: null, canGoBack: true)),
            AppPage.Told("server_refused"),
            AppPage.Told("qr_code", json => AppPage.WriteQrCode(json, 7, "<svg/>")),
            AppPage.Told("qr_code", json => AppPage.WriteQrCode(json, 8, svg: null)),
            AppPage.Told("sign_in_kept", json => json.WriteBoolean("is_kept", true)));
    }

    /// <summary>The Rust side pins that its request is this sample (host.rs).</summary>
    [Fact]
    public void AFinishedSignInIsReadAsThePageHandsItOver()
    {
        var login = SignInLogin.Read(Samples("host.json")["signed_in"]!.Deserialize<JsonElement>());
        Assert.Equal((new Uri("https://cinema.example/"), "9", "proof"), (login.Server, login.ProfileId, login.ProfileToken));
        Assert.Equal(("access", "refresh", 900L), (login.Tokens.AccessToken, login.Tokens.RefreshToken, login.Tokens.ExpiresIn));
        Assert.Equal(("7", "viewer"), (login.Tokens.User?.Id, login.Tokens.User?.Username));
        Assert.DoesNotContain("access", login.ToString()!, StringComparison.Ordinal);
    }

    [Theory]
    [InlineData("""{"file_id":"7","edition_id":null,"audio_index":1,"subtitle_index":-1,"starts_over":false}""", "7", 1, -1)]
    [InlineData("""{"file_id":null,"edition_id":null,"audio_index":null,"subtitle_index":null,"starts_over":true}""", null, null, null)]
    public void ThePlayerStartsWithThePagesFileAndTracks(string tracks, string? file, int? audio, int? subtitle)
    {
        using var json = JsonDocument.Parse(tracks);
        Assert.Equal(new PlaybackSelection(file, audio, subtitle), AppPage.ReadTracks(json.RootElement));
    }

    /// <summary>Only an episode's card has "episode" (native/bale-native/src/app_abi.rs, bale_app_menu_card).</summary>
    [Fact]
    public void AMenuIsAboutACardOrAnEpisode()
    {
        Assert.Equal(new MenuSubject(null, "1-2", Played: true), AppPage.ReadMenuSubject("""{"episode":"1-2","played":true}"""u8));
        var card = AppPage.ReadMenuSubject("""
            {"content_id":"film","type":"movie","title":"A film","episode_title":null,"overview":null,"image_url":null,"backdrop_url":null,
             "logo_url":null,"art":null,"progress":null,"position_seconds":null,"episodes_left":null,"progress_updated_at":null,
             "play_content_id":null,"series_id":null,"in_watchlist":true,"favorite":false,"played":true,"resolution":null,
             "audio_channels":null,"video_codec":null,"metadata":null,"collection":null}
            """u8);
        Assert.Null(card.Episode);
        Assert.Equal(("film", true, true), (card.Card!.ContentId, card.Card.InWatchlist, card.Card.Played));
    }

    [Fact]
    public void ACardsMenuIsReadAsThePageGivesIt()
    {
        var menu = Samples("card_menu.json").Deserialize(BaleCoreJson.Default.PageCardMenu)!;
        Assert.Equal("a", menu.ContentId);
        Assert.Equal([new(CardAction.RemoveFromHome, "Remove from Next Up")], menu.Entries);
    }

    /// <summary>The names of native/bale-app's <c>CardAction</c>.</summary>
    [Fact]
    public void EveryRowOfACardsMenuHasThePagesNameForIt()
    {
        string[] names = ["play", "watched", "favorite", "watchlist", "remove_from_home", "details"];
        var told = Enum.GetValues<CardAction>().Select(action => JsonNode.Parse(AppPage.Told("card_chosen", json => AppPage.WriteCardChosen(json, action)))!);
        Assert.Equal(names, told.Select(json => json["action"]!.GetValue<string>()));
    }

    [Theory]
    [InlineData("2026-11-02T03:00:00Z", "Nov 1")]
    [InlineData("2026-11-02T12:00:00+09:00", "Nov 1")]
    [InlineData("2026-11-02T05:00:00Z", "Nov 2")]
    public void ADayIsThatOfTheViewersTimeZone(string time, string day)
    {
        var zone = TimeZoneInfo.CreateCustomTimeZone("west", TimeSpan.FromHours(-5), null, null);
        var told = AppPage.Told("day", json => AppPage.WriteDay(json, time, zone, CultureInfo.GetCultureInfo("en-US")));
        Assert.Equal(day, JsonNode.Parse(told)!["day"]!.GetValue<string>());
    }

    [Fact]
    public void ThePageGetsTheProfilesBadges()
    {
        var attach = JsonNode.Parse(AppPage.Attach(false, CardOverlayPreferences.Default, [], 0, 0, NumberFormatInfo.InvariantInfo, new DateOnly(2026, 1, 2), audiobooks: false))!;
        Assert.False(attach["current"]!.GetValue<bool>());
        Assert.True(attach["badges"]!["enabled"]!.GetValue<bool>());
        Assert.NotEmpty(attach["badges"]!["items"]!.AsObject());
    }

    [Fact]
    public async Task APagesCallGetsTheLoginOfTheMoment()
    {
        var asked = new List<string?>();
        using var api = new BaleCoreApi("http://localhost", (rejected, _) =>
        {
            asked.Add(rejected);
            return Task.FromResult<IReadOnlyList<KeyValuePair<string, string>>>([new("Authorization", rejected is null ? "Bearer old" : "Bearer new")]);
        });
        Assert.Equal("""[["Authorization","Bearer old"]]""", Encoding.UTF8.GetString(await api.LoginAsync(null)));
        Assert.Equal("""[["Authorization","Bearer new"]]""", Encoding.UTF8.GetString(await api.LoginAsync("old")));
        Assert.Equal([null, "old"], asked);
    }

    [Theory]
    [InlineData(typeof(HttpRequestException), "\"network\"")]
    [InlineData(typeof(TimeoutException), "\"network\"")]
    [InlineData(typeof(OperationCanceledException), "\"other\"")]
    [InlineData(typeof(InvalidOperationException), "\"other\"")]
    public async Task ALoginThatFailsSaysWhetherTheServerCouldBeReached(Type error, string expected)
    {
        using var api = new BaleCoreApi("http://localhost", (_, _) =>
            Task.FromException<IReadOnlyList<KeyValuePair<string, string>>>((Exception)Activator.CreateInstance(error)!));
        Assert.Equal(expected, Encoding.UTF8.GetString(await api.LoginAsync(null)));
    }
}
