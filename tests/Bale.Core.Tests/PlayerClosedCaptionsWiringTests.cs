using Bale.Xbox.Services;
using FFmpegInteropX;

namespace Bale.Core.Tests;

/// <summary>
/// What the player page tells its subtitles in Rust of closed captions (docs/closed-captions.md), and what it does after a pick.
/// The page runs on the console only, so this is pinned by source; what the captions do is
/// native/bale-core/src/player_subtitles/tests/captions.rs, the rows PlaybackClosedCaptionsTests, the decoder its own Rust tests.
/// </summary>
public class PlayerClosedCaptionsWiringTests
{
    private static string Read(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, name)).ReplaceLineEndings("\n");

    private static string Section(string text, string from, string to)
    {
        var start = text.IndexOf(from, StringComparison.Ordinal);
        Assert.True(start >= 0, from);
        var end = text.IndexOf(to, start, StringComparison.Ordinal);
        Assert.True(end > start, to);
        return text[start..end];
    }

    private static void InOrder(string text, params string[] parts)
    {
        var at = -1;
        foreach (var part in parts)
        {
            var next = text.IndexOf(part, at + 1, StringComparison.Ordinal);
            Assert.True(next > at, "out of order or missing: " + part);
            at = next;
        }
    }

    [Fact]
    public void EveryMountOpensItsCaptionsBeforeItsSourceAndEndsThemBeforeItCloses()
    {
        var media = Read("PlayerPage.Media.cs.txt");
        // After the transport opened (an HLS mount's clock starts at its first segment) and before the FFmpeg source exists,
        // so the source is created with the mount's bale_cc_sink.
        InOrder(Section(media, "private static async Task OpenReaderAsync(", "private static FilmTuning DebugTuning("),
            "media.Transport.StartPlayerClockAt(startsAt);", "private async Task OpenPictureAsync(", "var captions = StartCaptions(media);",
            "media.SubtitleStreamIndex, media.SubtitleSinkToken, captions,", "media.Film.Open(request,");
        // Windows' own source hands over no packets, and its plan still decides whether captions stay on.
        InOrder(Section(Read("PlayerPage.Captions.cs.txt"), "private ulong StartCaptions(", "private async Task PickSubtitleAsync("),
            "_subtitles.OpenCaptions(media.Number, media.Opens.Source is null ? null : media.Route.VideoCodec, SubtitleNow());",
            "LogFailure(\"closed captions\", ex);", "return 0;");
        // On the UI thread, before the native sources close on the pool.
        InOrder(Section(Read("xbox-src/PlayerPage.Mount.cs"), "private void DisposeMount(Attempt attempt)", "private Task _mountClose"),
            "Cleanup(\"close the mount's subtitles\", _subtitles.CloseMount);", "media.Film.Close();");
    }

    [Fact]
    public void ChannelsAreLookedForOnTheTick()
    {
        InOrder(Section(Read("PlayerPage.cs.txt"), "private void OnTick(", "if (_seeking) return;"), "PushSubtitleClock();");
        Assert.Contains("if (_subtitles.SetClock(SubtitleNow(), force)) ShowTracks();", Read("PlayerPage.Subtitles.cs.txt"));
        // A new play begins without captions.
        InOrder(Read("PlayerPage.cs.txt"), "var attempt = _attempt = new Attempt(request, client);", "_subtitles.BeginPlay();");

        // The controls' current value and the Options shelf are of one list, with the channels last
        // (native/bale-app/src/player_face/tests/shelf.rs).
    }

    [Fact]
    public void PickingCcIsClientOnlyAndRemembersNothing()
    {
        // Selecting a subtitle from the shelf routes through the captions pick.
        Assert.Contains("case PlayerRequestKind.PickSubtitle: _ = PickAsync(PickSubtitleAsync((int)number)); break;", Read("xbox-src/PlayerPage.Face.cs"));

        var pick = Section(Read("PlayerPage.Captions.cs.txt"), "private async Task PickSubtitleAsync(int index)", "#if DEBUG_SERVER");
        InOrder(pick, "switch (_subtitles.Pick(index, SubtitleNow()))",
            "case SubtitlePick.AskServer:", "await ChangeTracksAsync(null, index);", "break;",
            "case SubtitlePick.AskServerCaptionsOff:", "ShowTracks();", "await ChangeTracksAsync(null, index);", "break;",
            // Captions over no subtitle of the server's: no replan.
            "case SubtitlePick.CaptionsOn:", "ShowTracks();", "break;",
            // A server subtitle goes Off first, as a step that is no preference.
            "case SubtitlePick.TurnOffServers:", "await ChangeTracksAsync(null, -1, remember: false);",
            "if (ReferenceEquals(_attempt, attempt)) _subtitles.SettlePick();", "ShowTracks();");
        foreach (var server in new[] { ".AskFor", ".Take(", ".PickTrack(", "SaveTrackPicks", "SaveTrackPreferenceAsync" })
            Assert.DoesNotContain(server, pick);

        // The Off a CC pick sends stages no pick, so its plan saves nothing.
        var change = Section(Read("PlayerPage.Tracks.cs.txt"), "private async Task ChangeTracksAsync(", "private async Task<bool?> TrySwitchAudioLocallyAsync(");
        InOrder(change, "private async Task ChangeTracksAsync(int? audioIndex, int? subtitleIndex, bool remember = true)",
            "pick = !remember ? null", "attempt.Play!.PickTrack(PlayerTrackKind.Audio, audio)");
    }

    /// <summary>
    /// Bale_gpu's side of a pick and a seek: another channel, and a flush by the fork's tap, take what was drawn off the overlay.
    /// </summary>
    [Fact]
    public void AnotherChannelAndASeekDropWhatTheDecoderHadDrawn()
    {
        InOrder(Read("bale_gpu_cc_mod.rs.txt"),
            "pub fn select(&self, channel: u32, service: u32) -> i32 {", "if inner.channel != channel {",
            "inner.decoder = Decoder::new(channel);", "inner.forget();", "inner.post();",
            "fn forget(&mut self) {", "self.history.clear();", "self.commands.push(LiveCommand::Clear);");
        InOrder(Read("bale_gpu_cc_mod.rs.txt"),
            "pub fn flush(&self) -> i32 {", "inner.restart();",
            "fn restart(&mut self) {", "self.reorder.flush();", "self.forget();",
            "fn forget(&mut self) {", "self.commands.push(LiveCommand::Clear);");
    }

    [Fact]
    public void TheDebugReadoutAndPickAreWired()
    {
        var server = Read("DebugServer.cs.txt");
        InOrder(server, "builder.Append(\"Skip markers: \").Append(player.DebugSkipMarkers).Append('\\n');",
            "builder.Append(\"Captions: \").Append(player.DebugCaptions).Append('\\n');");
        InOrder(server, "case (\"GET\", \"/captions\"):", "return await CaptionsAsync(null);",
            "case (\"POST\", \"/captions\"):", "query.GetValueOrDefault(\"action\") is not (\"cc\" or \"cc1\" or \"cc2\" or \"cc3\" or \"cc4\" or \"off\")",
            "return await CaptionsAsync(query[\"action\"]);");
        Assert.Contains("or \"/media-fault\" or \"/captions\" or", server);
        Assert.Contains("GET /captions, POST /captions?action={cc|cc1|cc2|cc3|cc4|off}", server);
        Assert.Contains("POST /captions?action=cc|cc1|cc2|cc3|cc4|off\\n\"", Read("DebugServer.Captions.cs.txt"));
        Assert.Contains("player.DebugPickCaptionsAsync(action)", Read("DebugServer.Captions.cs.txt"));

        // The debug pick takes the menu's own path: cc is CC1, cc1..cc4 each channel, only once found on this playback. What the
        // readout says is player_subtitles/tests/reports.rs.
        InOrder(Section(Read("PlayerPage.Captions.cs.txt"), "internal async Task<(string Status, string Body)> DebugPickCaptionsAsync(", "#endif"),
            "var channel = DebugCaptionChannel(action);", "(_subtitles.Captions.Found & (1u << (int)(wanted - 1))) == 0", "\"409 Conflict\"",
            "await PickSubtitleAsync(channel is { } row ? PlaybackClosedCaptions.TrackIndexOf(row) : -1);",
            "\"cc\" or \"cc1\" => 1u,", "\"cc2\" => 2u,", "\"cc3\" => 3u,", "\"cc4\" => 4u,", "_ => null,");

        var script = Read("bale-debug.sh");
        Assert.Contains("#   scripts/bale-debug.sh captions [cc|cc1|cc2|cc3|cc4|off]", script);
        Assert.Contains("! \"$2\" =~ ^(cc[1-4]?|off)$", script);
        Assert.Contains("curl --fail-with-body -sS --max-time 5 \"$BASE/captions\"", script);
        Assert.Contains("curl --fail-with-body -sS --max-time 45 -X POST -G \"$BASE/captions\" --data-urlencode \"action=$2\"", script);
    }
}
