#if DEBUG_SERVER
using System.Buffers;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>What the debug server and the test build's pane of figures do to it (native/bale-native/src/player_abi/debug.rs).</summary>
public sealed unsafe partial class PlayerFace
{
    private enum DebugAction : uint { TogglePane = 0, ScrollPane = 1, VersionNotice = 2, QualityNotice = 3, ResetLayer = 4 }

    /// <summary>The file of a debug play was read: this is its title.</summary>
    public void DebugTakeTitle(ItemDetail title) => Check("debug title", bale_player_debug_title(_id, title.Files.Title));

    /// <summary>The plan of a play that no server knows.</summary>
    public void DebugTakePlan(PlaybackPlan plan, string fileId)
    {
        var json = JsonSerializer.SerializeToUtf8Bytes(plan, PlaybackPlanJson.Default.PlaybackPlan);
        var file = Encoding.UTF8.GetBytes(fileId);
        fixed (byte* text = json)
        fixed (byte* name = file)
            Check("debug plan", bale_player_debug_plan(_id, text, (nuint)json.Length, name, (nuint)file.Length));
    }

    /// <returns>The pane is up now.</returns>
    public bool DebugTogglePane() => Do(DebugAction.TogglePane) == Yes;

    public void DebugScrollPane(double by) => Do(DebugAction.ScrollPane, by);

    public void DebugFillPane(IReadOnlyList<(string Label, string Value)> rows)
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
        fixed (byte* text = buffer.WrittenSpan) Check("debug pane", bale_player_debug_pane(_id, text, (nuint)buffer.WrittenCount));
    }

    public void DebugShowVersionNotice() => Do(DebugAction.VersionNotice);

    public void DebugShowQualityNotice() => Do(DebugAction.QualityNotice);

    /// <summary>Takes the drawn layer down, as if it had never been opened.</summary>
    public void DebugResetLayer() => Do(DebugAction.ResetLayer);

    /// <summary>Whether the pane is drawn, and how.</summary>
    public (bool IsDrawn, string Text) DebugPane
    {
        get
        {
            var parts = Read(0).Split(' ', 2);
            return (parts[0] == "true", parts.Length > 1 ? parts[1] : string.Empty);
        }
    }

    /// <summary>The marks in use, the settings about them and the skip pill (counts and kinds only).</summary>
    public string DebugSkipMarkers => Read(1);

    private int Do(DebugAction action, double value = 0) => Check("debug", bale_player_debug_do(_id, (uint)action, value));

    private string Read(uint what)
    {
        byte* text = null;
        nuint length = 0;
        return Check("debug", bale_player_debug_read(_id, what, &text, &length)) == 0 ? Take(text, length) : "none";
    }

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_title(ulong player, BaleCorePage title);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_plan(ulong player, byte* json, nuint length, byte* file, nuint fileLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_do(ulong player, uint action, double value);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_pane(ulong player, byte* json, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_player_debug_read(ulong player, uint what, byte** text, nuint* length);
}
#endif
