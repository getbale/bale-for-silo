using System.Text.Json;
using Bale.Core.Native;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;

namespace Bale.Xbox;

/// <summary>
/// What the player asks of its page (native/bale-app/src/player_host.rs's <c>Ask</c>), which has the elements, the switch of HDMI and
/// what only .NET has. The names are held to player.json's (PlayerHostTests).
/// </summary>
public sealed partial class PlayerPage : IPlayerPage
{
    /// <summary>What a method returns that is no answer.</summary>
    private const int Done = 0;

    private readonly DisplayHdrOutput _hdmi = new();
    private FilmPicture? _picture;
    private IDisposable? _resources, _gcLatency;

    int IPlayerPage.Carry(ulong number, string what, JsonElement ask)
    {
        switch (what)
        {
            // Questions
            case "free_memory": Answer(number, what, FreeMemoryAsync()); break;
            case "enable_hdr": Answer(number, what, _hdmi.TryEnableHdr10Async()); break;
            case "match_display": Answer(number, what, MatchDisplayAsync(ask)); break;
            case "restore_display": Answer(number, what, RestoreDisplayAsync()); break;

            // At once
            case "open_layer": return (int)OpenLayer();
            case "close_layer": CloseLayer(); break;
            case "show_picture": ShowPicture(Film(ask)); break;
            case "hide_picture": HidePicture(Film(ask)); break;
            case "open_error": OpenError(); break;
            case "close_error": CloseError(); break;

            // The elements
            case "show_host": ShowControls(Is(ask, "is_shown")); break;
            case "let_host_focus": LetControlsFocus(Is(ask, "takes_focus")); break;
            case "focus_host": FocusControls(); break;
            case "focus_page": FocusPage(); break;
            case "announce": _controls?.FocusChanged(-1, Text(ask, "name")); break;
            case "hide_subtitles": SubtitleLayer.Opacity = Is(ask, "is_hidden") ? 0 : 1; break;
            case "name_page": AutomationProperties.SetName(this, Text(ask, "name")); break;

            // The memory
            case "take_resources": _resources ??= PlaybackResources.Lifetime.EnterPlayer(); break;
            case "end_resources": End(ref _resources); break;
            case "take_gc_lease": _gcLatency ??= PlaybackGcLatency.Shared.Acquire(); break;
            case "end_gc_lease": End(ref _gcLatency); break;
            case "free_playback_memory": _ = PlaybackMemoryRelease.Shared.Schedule(); break;
            case "release_idle_memory": PlaybackResources.ReleaseIdle("teardown"); break;

            // The end
            case "finish_suspend": FinishSuspends(); break;
            case "over": Over(); break;
#if DEBUG_SERVER
            default: return DebugCarry(number, what, ask);
#endif
        }
        return Done;
    }

    private static ulong Film(JsonElement ask) => ask.GetProperty("film").GetUInt64();

    private static bool Is(JsonElement ask, string name) => ask.GetProperty(name).GetBoolean();

    private static string Text(JsonElement ask, string name) => ask.GetProperty(name).GetString()!;

    // ---- Questions

    private async void Answer(ulong number, string what, Task<bool> answer)
    {
        byte[] json;
        try { json = PlayerAnswer.Is(await answer); }
        catch (Exception ex)
        {
            LogFailure(what, ex);
            json = PlayerAnswer.Failed(ex.HResult);
        }
        _player?.Answer(number, json);
    }

    private static Task<bool> FreeMemoryAsync()
    {
        UiResidency.EnterPlayback();
        return PlaybackMemoryRelease.Shared.WaitAsync(PlaybackMemoryRelease.StartWaitLimit);
    }

    private async Task<bool> RestoreDisplayAsync()
    {
        await _hdmi.RestoreAsync();
        return true;
    }

    private Task<bool> MatchDisplayAsync(JsonElement ask)
    {
#if DEBUG_SERVER
        return _hdmi.TryMatchContentAsync(Is(ask, "hdr10"), Number("frame_rate")?.GetDouble(), Number("width")?.GetInt64(),
            Number("height")?.GetInt64());

        JsonElement? Number(string name) => ask.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number : null;
#else
        // Only a debug build goes by the film.
        return Is(ask, "hdr10") ? _hdmi.TryEnableHdr10Async() : RestoreDisplayAsync();
#endif
    }

    // ---- The film

    private void ShowPicture(ulong film)
    {
        // Debug captures only our safe Bale diagnostics; production keeps the native logger off.
        FfmpegLogging.Configure();
        var picture = _picture = new FilmPicture(film, VideoHost);
        picture.Show((place, size) => _player!.ShowFilm(film, place, size));
    }

    private void HidePicture(ulong film)
    {
#if DEBUG_SERVER
        _figures.PictureGoes(film);
#endif
        if (_picture is not { } picture || picture.Film != film) return;
        _picture = null;
        picture.Dispose();
    }

    // ---- The memory and the end

    private static void End(ref IDisposable? lease)
    {
        lease?.Dispose();
        lease = null;
    }

    /// <summary>Nothing more comes from the player. What it took it has given back, unless it broke.</summary>
    private void Over()
    {
        FinishSuspends();
        End(ref _gcLatency);
        End(ref _resources);
    }
}
