#if DEBUG_SERVER
using System.Text;
using System.Text.Json;
using Bale.Core.Native;
using Bale.Xbox.Services;
using Windows.System;

namespace Bale.Xbox;

/// <summary>What the debug server asks of the player, and what the player asks only in a debug build.</summary>
public sealed partial class PlayerPage
{
    private const string NoPipeline = "no active player pipeline\n";

    private readonly DebugPlayerFigures _figures = new();
    /// <summary>What the pane of figures shows.</summary>
    private IReadOnlyList<(string Label, string Value)> _paneRows = [];

    private int DebugCarry(ulong number, string what, JsonElement ask)
    {
        switch (what)
        {
            case "probe_file": _ = ProbeFileAsync(number, Film(ask)); break;
            case "debug_settings": _player!.DebugSet(DebugPlayerSettings.Read()); break;
            case "take_hang": return DebugStartBudget.TakeHang() switch { "open" => 1, "ready" => 2, _ => 0 };
            case "take_seek_hang": return DebugSeekWatchdog.TakeHang() ? 1 : 0;
            case "reply": _player!.DebugReplied(ask.GetProperty("number").GetUInt64(), Text(ask, "status"), Text(ask, "body")); break;
            case "film_comes": _figures.FilmComes(); break;
            case "rav1g_comes": DebugRav1gLog.Reset(); break;
            case "picture_there": if (_picture?.Film == Film(ask)) _picture.DebugCount(ask.GetProperty("format").GetUInt32()); break;
            case "observe_frames": _figures.Observe(Film(ask), (nint)ask.GetProperty("observer").GetUInt64()); break;
            case "note_seek": _figures.NoteSeek(Film(ask), Is(ask, "runs")); break;
            case "smoothness": DebugPlayerFigures.LogSmoothness(ask); break;
            case "figures": if (_figures.Take(ask) && DebugStatsVisible) FillPane(); break;
        }
        return Done;
    }

    // ---- The figures

    internal bool DebugStatsVisible { get; private set; }

    internal IReadOnlyList<(string Label, string Value)> DebugStatsRows
    {
        get
        {
            // stats and where must see the film as it is now, not as it was at the last second.
            _player?.DebugDo(PlayerDebugAction.ReadFigures);
            return _figures.Rows;
        }
    }

    internal string DebugLateFrameTrace => _figures.LateFrameTrace;

    internal void ResetDebugLateFrameTrace() => _figures.ResetLateFrameTrace();

    internal void ToggleDebugStats()
    {
        DebugStatsVisible = _player?.DebugDo(PlayerDebugAction.TogglePane) == true;
        _paneRows = [];
        if (DebugStatsVisible) FillPane();
    }

    internal void RefreshDebugStatsRows()
    {
        if (DebugStatsVisible) FillPane();
    }

    private void FillPane()
    {
        var rows = _figures.Rows.Where(row => !DebugServer.StatsRowFilter.IsHidden(row.Label)).ToArray();
        if (_paneRows.SequenceEqual(rows)) return;
        _paneRows = rows;
        _player?.DebugFillPane(rows);
    }

    /// <summary>Right stick (keyboard U/N) scrolls the stats pane while it's open; true when handled.</summary>
    internal bool ScrollDebugStats(VirtualKey key)
    {
        if (!DebugStatsVisible) return false;
        double? step = key switch
        {
            VirtualKey.GamepadRightThumbstickUp or VirtualKey.U => -60,
            VirtualKey.GamepadRightThumbstickDown or VirtualKey.N => 60,
            _ => null,
        };
        if (step is not { } delta) return false;
        _player?.DebugDo(PlayerDebugAction.ScrollPane, delta);
        return true;
    }

    // ---- What the debug server reads

    private string DebugRead(PlayerDebugText what, string without = "") => _player?.DebugRead(what) ?? without;

    /// <summary>"true" or "false" for whether it is drawn, and then the text.</summary>
    private (bool IsDrawn, string Text) DebugDrawn(PlayerDebugText what)
    {
        var parts = DebugRead(what).Split(' ', 2);
        return (parts[0] == "true", parts.Length > 1 ? parts[1] : string.Empty);
    }

    internal string DebugRustStatsPane => DebugDrawn(PlayerDebugText.Pane) is var pane
        ? DebugServer.DrawnLine("stats_pane", pane.IsDrawn, pane.Text) : string.Empty;

    internal string DebugRustError => DebugDrawn(PlayerDebugText.Error) is var error
        ? DebugServer.DrawnLine("error", error.IsDrawn, error.Text) : string.Empty;

    internal string DebugError => DebugDrawn(PlayerDebugText.Error).Text;

    /// <summary>What it opened with: the title, and the version of it.</summary>
    internal (string Content, string File) DebugPlays => DebugRead(PlayerDebugText.Plays, "none\nauto").Split('\n', 2) is [var content, var file]
        ? (content, file) : ("none", "auto");

    internal string DebugPlayback => DebugRead(PlayerDebugText.Playback);
    internal string DebugSkipMarkers => DebugRead(PlayerDebugText.SkipMarkers, "none");
    internal string DebugHdrOutput => DebugRead(PlayerDebugText.HdrOutput);
    internal string DebugCaptions => DebugRead(PlayerDebugText.Captions);
    internal string? DebugAudioTracks => _player?.DebugRead(PlayerDebugText.AudioTracks);
    internal string DebugStartBudgetState => DebugRead(PlayerDebugText.StartBudget, "mount: none\n");
    internal string DebugSeekWatchdogState => DebugRead(PlayerDebugText.SeekWatchdog, "seek: none\n");
    internal string DebugBuffering => DebugRead(PlayerDebugText.Buffering);
    internal string DebugSubtitleStats => DebugRead(PlayerDebugText.Subtitles);

    internal string DebugPlanDelivery =>
        $"Plan: delivery={DebugNavigationHistory.Identity(DebugRead(PlayerDebugText.Delivery, "none"))}\n" + DebugRead(PlayerDebugText.Diagnostics);

    internal bool DebugNavigationReady => DebugRead(PlayerDebugText.Comes) == "there";
    internal bool DebugNavigationFailed => DebugRead(PlayerDebugText.Comes) == "failed";

    internal (string Status, string Body) DebugNavigationFailure =>
        DebugRead(PlayerDebugText.Failure).Split('\n', 2) is [var status, var body] ? (status, body)
            : ("500 Internal Server Error", "Playback failed\n");

    // ---- What it has the player do

    private async Task<(string Status, string Body)> DebugCommandAsync(PlayerDebugCommand command, double value = 0, bool flag = false,
        string without = NoPipeline)
    {
        if (_player is null) return ("409 Conflict", without);
        return await _player.DebugCommandAsync(command, value, flag) ?? ("409 Conflict", without);
    }

    // Use the same shutdown as Back; do not leave a decoder/session alive behind another page.
    internal Task DebugStopForNavigationAsync() => DebugCommandAsync(PlayerDebugCommand.Stop);

    internal Task<(string Status, string Body)> DebugSetPlaybackAsync(DebugPlaybackControl request) => DebugCommandAsync(request switch
    {
        DebugPlaybackControl.Play => PlayerDebugCommand.Play,
        DebugPlaybackControl.Pause => PlayerDebugCommand.Pause,
        _ => PlayerDebugCommand.Toggle,
    });

    internal Task<(string Status, string Body)> DebugSeekAsync(DebugPlaybackSeek request) =>
        DebugCommandAsync(PlayerDebugCommand.Seek, request.Seconds, request.Pause);

    internal Task<(string Status, string Body)> DebugPickAudioAsync(int ordinal) =>
        DebugCommandAsync(PlayerDebugCommand.PickAudio, ordinal, without: "no active playback\n");

    /// <param name="action">cc and cc1 are CC1, cc2 to cc4 the others; anything else is off.</param>
    internal Task<(string Status, string Body)> DebugPickCaptionsAsync(string action)
    {
        var channel = action switch { "cc" or "cc1" => 1, "cc2" => 2, "cc3" => 3, "cc4" => 4, _ => 0 };
        return DebugCommandAsync(PlayerDebugCommand.PickCaptions, channel, channel != 0);
    }

    internal Task<(string Status, string Body)> DebugFailPlaybackAsync() => DebugCommandAsync(PlayerDebugCommand.Fail);

    internal Task<(string Status, string Body)> DebugBufferingStallAsync(double milliseconds) =>
        DebugCommandAsync(PlayerDebugCommand.Stall, milliseconds);

    internal void DebugShowVersionNotice() => _player?.DebugDo(PlayerDebugAction.VersionNotice);

    internal void DebugShowBufferingNotice() => _player?.DebugDo(PlayerDebugAction.QualityNotice);

    internal void ResetPlayerLayer() => _player?.DebugDo(PlayerDebugAction.ResetLayer);

    internal (string Status, string Body) DebugLoadSubtitles(uint format, byte[] utf8, IReadOnlyList<(string Name, byte[] Data)> fonts)
    {
        const int notReady = unchecked((int)0x8007139F); // ERROR_INVALID_STATE
        var named = fonts.Select(font => (Encoding.UTF8.GetBytes(font.Name), font.Data)).ToArray();
        var hr = _player?.DebugLoadSubtitles((PlayerDebugSubtitles)format, utf8, named) ?? notReady;
        if (hr == notReady) return ("409 Conflict", NoPipeline);
        if (hr < 0) return ("500 Internal Server Error", $"subtitle overlay load failed hr=0x{unchecked((uint)hr):X8}\n");
        return ("200 OK", $"Loaded: fonts={fonts.Count}\n" + DebugSubtitleStats);
    }

    internal (string Status, string Body) DebugClearSubtitles()
    {
        _player?.DebugClearSubtitles();
        return ("200 OK", "Cleared\n" + DebugSubtitleStats);
    }

    // ---- A file without a server

    /// <summary>The file that the next player opens with was asked for as this.</summary>
    internal static DebugPlayUrlRequest? DebugFile { get; set; }

    /// <summary>Looks into the file through the film's own reader, before the film opens on it.</summary>
    private async Task ProbeFileAsync(ulong number, ulong film)
    {
        try
        {
            var file = _debugFile ?? throw new InvalidOperationException("No debug file plays.");
            FfmpegLogging.Configure(); // Native libavformat logging must go through the same redacting filter.
            var probe = await Task.Run(() =>
            {
                using var bytes = DebugFilm.OpenFile(film);
                return DebugFileProbeReader.Read(bytes, CancellationToken.None);
            });
            _player?.DebugProbed(number, file.Detail(probe), PlayerDebugAnswer.Probed(file.Plan(probe), probe.Describe()));
        }
        catch (DebugPlayUrlException ex) { _player?.DebugRefused(number, ex.Message); }
        // The player logs it.
        catch (Exception ex) { _player?.Answer(number, PlayerAnswer.Failed(ex.HResult)); }
    }

    /// <summary>The one that this player opened with.</summary>
    private readonly DebugPlayUrlRequest? _debugFile = DebugFile;
}
#endif
