using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

// The viewer picks a file or a track: what the server is sent, and what the player is started with. What a pick does to the page
// is tested in native/bale-core/src/title_page/tests/picks.rs.
public sealed partial class TitlePageTests
{
    private const string ReadsTheEpisode = "GET catalog/items/1-1";

    private static PlaybackSelectorOption Row(TitlePage page, PlaybackSelectorKind kind, string title) =>
        page.Menu(kind)!.Single(row => row.Title == title);

    [Fact]
    public void NextUpPicksWriteSeriesSignaturesAndAutoDeletesWithoutStartingPlayback() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        var view = await silo.ShowAsync(page);
        // The title is read again after each write, as the server plays other tracks now.
        async Task PickAsync(PlaybackSelectorKind kind, string row, string write)
        {
            var asked = silo.Asked.Length;
            view.Shown.Clear();
            page.Pick(kind, Row(page, kind, row));
            Assert.Equal("top", Assert.Single(view.Shown));
            await view.Until(() => view.Shown.Count == 2);
            Assert.Equal(new[] { write, ReadsTheEpisode }, silo.Asked[asked..]);
        }

        await PickAsync(PlaybackSelectorKind.Audio, "Japanese", "PUT audio-prefs/show");
        Assert.Equal("Japanese Stereo · Subtitles English · 4K", view.Hero("details"));
        var audio = silo.Sent("audio-prefs/show");
        Assert.Equal(1, audio.GetProperty("audio_track_index").GetInt32());
        Assert.Equal("jpn", audio.GetProperty("track_signature").GetProperty("language").GetString());
        Assert.False(audio.GetProperty("track_signature").TryGetProperty("default", out _));

        await PickAsync(PlaybackSelectorKind.Subtitles, "French", "PUT subtitle-prefs/show");
        var subtitle = silo.Sent("subtitle-prefs/show");
        Assert.Equal(0, subtitle.GetProperty("subtitle_track_index").GetInt32());
        Assert.Equal("external", subtitle.GetProperty("track_signature").GetProperty("source").GetString());
        Assert.True(subtitle.GetProperty("track_signature").GetProperty("hearing_impaired").GetBoolean());
        Assert.False(subtitle.TryGetProperty("show_forced_subtitles", out _));
        Assert.Equal(new PlaybackSelection(AudioIndex: 1, SubtitleIndex: 0), (await page.LaunchAsync("1-1"))!.Selection);

        await PickAsync(PlaybackSelectorKind.Audio, "Auto", "DELETE audio-prefs/show");
        await PickAsync(PlaybackSelectorKind.Subtitles, "Auto", "DELETE subtitle-prefs/show");
        Assert.Equal("English 5.1 · Subtitles English · 4K", view.Hero("details"));
        Assert.Empty(silo.Failures);
    });

    [Fact]
    public void AVersionPickIsForThisPlayAlone() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        var view = await silo.ShowAsync(page);
        var asked = silo.Asked.Length;
        page.Pick(PlaybackSelectorKind.Version, page.Menu(PlaybackSelectorKind.Version)!.Single(row => row.FileId == "g"));
        Assert.Equal("Subtitles off · HD", view.Hero("details"));
        Assert.Equal(new PlaybackSelection("g", SubtitleIndex: -1), (await page.LaunchAsync("1-1"))!.Selection);
        await silo.Client.Detail.WhenWritesSettledAsync();
        Assert.Equal(asked, silo.Asked.Length);
    });

    [Fact]
    public void APickIsSavedWhileAnotherWriteRunsAndStaysWhenItIsRefused() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        var view = await silo.ShowAsync(page);
        var favorite = silo.Hold("favorites/show");
        page.Tell(new TitlePageEvent.Toggle("favorite"));
        silo.Refuse("subtitle-prefs/show");
        page.Pick(PlaybackSelectorKind.Subtitles, Row(page, PlaybackSelectorKind.Subtitles, "Off"));
        Assert.Null(view.Hero("alert"));

        await view.Until(() => view.Hero("alert") is not null);
        Assert.Equal("Couldn't save that playback choice. Try again.", view.Hero("alert"));
        Assert.Equal("Title page: write playback choice", Assert.Single(silo.Failures));
        // Neither waits for the other. The page's reads may still come in among them.
        Assert.Equal(new[] { "PUT favorites/show", "PUT subtitle-prefs/show" },
            silo.Asked.Where(asked => asked.StartsWith("PUT ", StringComparison.Ordinal)).Order(StringComparer.Ordinal));
        Assert.Equal(-1, (await page.LaunchAsync("1-1"))!.Selection.SubtitleIndex);
        favorite.SetResult();
        await silo.Client.Detail.WhenWritesSettledAsync();
        Assert.Contains(page.More().Rows, row => row.Label == "Remove from Favorites");
    });

    /// <summary>The settings are read again on each visit.</summary>
    [Fact]
    public void WhatAutoGoesByDrawsTheTopWhenItIsSomethingElse() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        Assert.Same(English, page.Auto);
        var view = await silo.ShowAsync(page);
        view.Shown.Clear();
        page.GoBy(new("en", new("en", "always"), new(["aac", "eac3"])));
        Assert.Empty(view.Shown);
        page.GoBy(new("ja", null, new([])));
        Assert.Equal("top", Assert.Single(view.Shown));
        Assert.Equal("Japanese Stereo", view.Hero("details")!.Split(" · ")[0]);
    });

    /// <summary>What a return finds at the server, after picks in the player.</summary>
    [Fact]
    public void AStartHasTheTracksChosenInThePlayer() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        await silo.ShowAsync(page);
        page.Pick(PlaybackSelectorKind.Subtitles, Row(page, PlaybackSelectorKind.Subtitles, "Off"));
        await silo.Client.Detail.WhenWritesSettledAsync();
        page.Detach();
        silo.Language = "fr";
        page.Tell(new TitlePageEvent.Saved(Audio: false, Subtitle: true));
        var view = new View();
        page.Attach(view, changed: true);
        await view.Until(() => view.Hero("details") == "English 5.1 · Subtitles French · 4K");
        var start = (await page.LaunchAsync("1-1"))!;
        Assert.Equal(("fr", 0), (ChosenSubtitles(start.Title), start.Selection.SubtitleIndex));
    });

    /// <summary>The debug server asks for a file which the page's title may not have yet.</summary>
    [Fact]
    public void AFileIsPickedWithTheTitleItWasFoundIn() => PageThread.Run(async () =>
    {
        using var silo = new Silo();
        using var page = silo.Page();
        page.GoBy(English);
        var view = await silo.ShowAsync(page);
        silo.Watch("1-1");
        silo.Language = "de";
        view.Shown.Clear();
        page.PickFile(await silo.Client.Detail.LoadAsync("1-1"), "g");
        Assert.Equal("top", Assert.Single(view.Shown));
        var start = (await page.LaunchAsync("1-1"))!;
        Assert.Equal(("g", "de", 0.0), (start.Selection.FileId, ChosenSubtitles(start.Title), start.Title.PlaybackPositionSeconds));
        Assert.Equal("g", page.Progress().File);
    });
}
