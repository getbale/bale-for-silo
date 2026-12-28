#if DEBUG_SERVER
using System.Buffers;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>What the debug server does with the drawn controls (player/debug_abi.rs's <c>bale_player_debug_do</c>).</summary>
public enum PlayerDebugAction : uint { TogglePane = 0, ScrollPane = 1, ReadFigures = 5 }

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

    /// <summary>What the subtitles over the film count.</summary>
    /// <returns>Null: they can't say now.</returns>
    public string? DebugReadSubtitles()
    {
        byte* text = null;
        nuint length = 0;
        if (bale_player_debug_read_subtitles(Id, &text, &length) != 0 || text == null) return null;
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

    /// <summary>The rows of the figures with what only .NET knows, from inside the question for them. An HRESULT.</summary>
    public int DebugCompleteRows(IReadOnlyList<(string Label, string Value)> rows)
    {
        var json = Rows(rows);
        fixed (byte* text = json) return bale_player_debug_rows(Id, text, (nuint)json.Length);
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

    /// <summary>What the file is that plays without a server.</summary>
    public void DebugProbed(ulong number, byte[] facts)
    {
        fixed (byte* json = facts) Marshal.ThrowExceptionForHR(bale_player_debug_probed(Id, number, json, (nuint)facts.Length));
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

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_read_subtitles(ulong player, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_do(ulong player, uint action, double value);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_pane(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_rows(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_settings(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_probed(ulong player, ulong number, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_refused(ulong player, ulong number, byte* reason, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_subtitles(ulong player, uint format, byte* script, nuint length, Font* fonts, nuint count);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
}

#endif
