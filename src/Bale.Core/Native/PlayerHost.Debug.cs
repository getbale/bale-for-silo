#if DEBUG_SERVER
using System.Buffers;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>What the debug server has the player do; it answers with <c>reply</c> (player/debug_abi.rs's <c>command</c>).</summary>
public enum PlayerDebugCommand : uint
{
    Play = 0,
    Pause = 1,
    /// <summary>To a second of the title; the flag: it pauses there.</summary>
    Seek = 2,
    /// <summary>The audio track with this place in the catalog.</summary>
    PickAudio = 3,
    /// <summary>The channel of closed captions; without the flag: off.</summary>
    PickCaptions = 4,
    Fail = 5,
    /// <summary>The buffering's controller hears a wait of so many milliseconds.</summary>
    Stall = 6,
    /// <summary>As with Back, but the page stays.</summary>
    Stop = 7,
    Toggle = 8,
}

/// <summary>What the debug server reads of the player (player/debug.rs's <c>Text</c>).</summary>
public enum PlayerDebugText : uint
{
    /// <summary>"true" or "false" for whether the pane of figures is drawn, and then its text.</summary>
    Pane = 0,
    /// <summary>The marks in use, the settings about them and the skip pill (counts and kinds only).</summary>
    SkipMarkers = 1,
    Playback = 2,
    /// <summary>"true" or "false" for whether the error screen is drawn, and then its message.</summary>
    Error = 3,
    Delivery = 4,
    Diagnostics = 5,
    /// <summary>An HTTP status, and its body on the next line.</summary>
    Failure = 6,
    /// <summary>"not yet", "there" or "failed".</summary>
    Comes = 7,
    Captions = 8,
    AudioTracks = 9,
    StartBudget = 10,
    SeekWatchdog = 11,
    Buffering = 12,
    HdrOutput = 13,
    Subtitles = 14,
    /// <summary>The title that the visit opened with, and on a line of its own the version of it: "auto" when nobody chose one.</summary>
    Plays = 15,
}

/// <summary>What the debug server does with the drawn controls (player/debug_abi.rs's <c>bale_player_debug_do</c>).</summary>
public enum PlayerDebugAction : uint { TogglePane = 0, ScrollPane = 1, VersionNotice = 2, QualityNotice = 3, ResetLayer = 4, ReadFigures = 5 }

/// <summary>The formats of a subtitle file that the debug server sends.</summary>
public enum PlayerDebugSubtitles : uint { Ass = 0, SubRip = 1, WebVtt = 2 }

/// <summary>What the debug server and the test build's pane of figures do to it (native/bale-native/src/player/debug_abi.rs).</summary>
public sealed unsafe partial class PlayerHost
{
    [StructLayout(LayoutKind.Sequential)]
    private struct Font
    {
        public byte* Name;
        public nuint NameLength;
        public byte* Data;
        public nuint DataLength;
    }

    private static ulong s_commands;
    private readonly Dictionary<ulong, TaskCompletionSource<(string Status, string Body)?>> _commands = [];

    /// <summary>Its answer comes when it is done. Null: the visit is over.</summary>
    public Task<(string Status, string Body)?> DebugCommandAsync(PlayerDebugCommand command, double value = 0, bool flag = false)
    {
        var number = ++s_commands;
        var answer = new TaskCompletionSource<(string Status, string Body)?>(TaskCreationOptions.RunContinuationsAsynchronously);
        _commands[number] = answer;
        if (bale_player_debug_command(Id, number, (uint)command, value, flag ? 1 : 0) < 0)
        {
            _commands.Remove(number);
            answer.SetResult(null);
        }
        return answer.Task;
    }

    /// <summary>The page passes on what the player answered.</summary>
    public void DebugReplied(ulong number, string status, string body)
    {
        if (_commands.Remove(number, out var command)) command.TrySetResult((status, body));
    }

    /// <summary>There is nobody left to answer.</summary>
    private void DebugOver()
    {
        foreach (var command in _commands.Values) command.TrySetResult(("409 Conflict", "no active player pipeline\n"));
        _commands.Clear();
    }

    /// <returns>Null: there is none now.</returns>
    public string? DebugRead(PlayerDebugText what)
    {
        byte* text = null;
        nuint length = 0;
        if (bale_player_debug_read(Id, (uint)what, &text, &length) != 0 || text == null) return null;
        try { return Encoding.UTF8.GetString(text, checked((int)length)); }
        finally { bale_ui_free(text, length); }
    }

    /// <returns>Of <see cref="PlayerDebugAction.TogglePane"/>: the pane is up now.</returns>
    public bool DebugDo(PlayerDebugAction action, double value = 0) => bale_player_debug_do(Id, (uint)action, value) == Yes;

    public void DebugFillPane(IReadOnlyList<(string Label, string Value)> rows)
    {
        var json = Rows(rows);
        fixed (byte* text = json) bale_player_debug_pane(Id, text, (nuint)json.Length);
    }

    /// <summary>The rows of the figures with what only .NET knows, from inside the question for them.</summary>
    public void DebugCompleteRows(IReadOnlyList<(string Label, string Value)> rows)
    {
        var json = Rows(rows);
        fixed (byte* text = json) bale_player_debug_rows(Id, text, (nuint)json.Length);
    }

    private static byte[] Rows(IReadOnlyList<(string Label, string Value)> rows)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartArray();
            foreach (var (label, value) in rows)
            {
                json.WriteStartArray();
                json.WriteStringValue(label);
                json.WriteStringValue(value);
                json.WriteEndArray();
            }
            json.WriteEndArray();
        }
        return buffer.WrittenSpan.ToArray();
    }

    /// <summary>The debug server's switches, from inside the question for them.</summary>
    public void DebugSet(byte[] settings)
    {
        fixed (byte* json = settings) Marshal.ThrowExceptionForHR(bale_player_debug_settings(Id, json, (nuint)settings.Length));
    }

    /// <summary>The next player opens with this file, which no server knows.</summary>
    public static void DebugPrepare(ItemDetail title, byte[] file)
    {
        fixed (byte* json = file)
            Marshal.ThrowExceptionForHR(bale_player_debug_prepare(title.Files.Title, json, (nuint)file.Length));
    }

    /// <summary>What that file turned out to be.</summary>
    public void DebugProbed(ulong number, ItemDetail title, byte[] probed)
    {
        fixed (byte* json = probed) bale_player_debug_probed(Id, number, title.Files.Title, json, (nuint)probed.Length);
    }

    /// <param name="reason">One of Bale's own texts, never one of an exception.</param>
    public void DebugRefused(ulong number, string reason)
    {
        var words = Encoding.UTF8.GetBytes(reason);
        fixed (byte* text = words) bale_player_debug_refused(Id, number, text, (nuint)words.Length);
    }

    /// <summary>Draws a subtitle file over the film that plays, with these fonts (a name and a font file each).</summary>
    /// <returns>The layer's result.</returns>
    public int DebugLoadSubtitles(PlayerDebugSubtitles format, byte[] script, IReadOnlyList<(byte[] Name, byte[] Data)> fonts)
    {
        var pins = new List<GCHandle>();
        var given = new Font[fonts.Count];
        try
        {
            for (var i = 0; i < given.Length; i++)
                given[i] = new()
                {
                    Name = Pin(fonts[i].Name), NameLength = (nuint)fonts[i].Name.Length,
                    Data = Pin(fonts[i].Data), DataLength = (nuint)fonts[i].Data.Length,
                };
            // An empty file is a file: only a null pointer takes the subtitles away.
            var text = Pin(script.Length == 0 ? [0] : script);
            fixed (Font* first = given)
                return bale_player_debug_subtitles(Id, (uint)format, text, (nuint)script.Length, first, (nuint)given.Length);
        }
        finally
        {
            foreach (var pin in pins) pin.Free();
        }

        byte* Pin(byte[] bytes)
        {
            var pin = GCHandle.Alloc(bytes, GCHandleType.Pinned);
            pins.Add(pin);
            return (byte*)pin.AddrOfPinnedObject();
        }
    }

    /// <summary>Takes all subtitles away.</summary>
    public int DebugClearSubtitles() => bale_player_debug_subtitles(Id, 0, null, 0, null, 0);

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_command(ulong player, ulong number, uint kind, double value, int flag);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_read(ulong player, uint what, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_do(ulong player, uint action, double value);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_pane(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_rows(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_settings(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_prepare(BaleCorePage title, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_probed(ulong player, ulong number, BaleCorePage title, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_refused(ulong player, ulong number, byte* reason, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_subtitles(ulong player, uint format, byte* script, nuint length, Font* fonts, nuint count);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
}

/// <summary>What the debug server says to the player beside its settings (native/bale-app/src/player_host/debug.rs).</summary>
public static class PlayerDebugAnswer
{
    /// <summary>A file to play without a server.</summary>
    /// <param name="subtitle">The subtitle stream that is shown.</param>
    /// <param name="claim">The AV1 height that is claimed, for the figures.</param>
    public static byte[] File(string file, double? place, PlaybackPlan plan, int? subtitle, int claim) => PlayerAnswer.Json(json =>
    {
        json.WriteString("file", file);
        if (place is { } seconds) json.WriteNumber("place", seconds);
        json.WritePropertyName("plan");
        JsonSerializer.Serialize(json, plan, PlaybackPlanJson.Default.PlaybackPlan);
        if (subtitle is { } stream) json.WriteNumber("subtitle", stream);
        json.WriteNumber("claim", claim);
    });

    /// <summary>What it turned out to be.</summary>
    public static byte[] Probed(PlaybackPlan plan, string words) => PlayerAnswer.Json(json =>
    {
        json.WritePropertyName("plan");
        JsonSerializer.Serialize(json, plan, PlaybackPlanJson.Default.PlaybackPlan);
        json.WriteString("words", words);
    });
}
#endif
