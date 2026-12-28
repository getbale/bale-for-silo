using System.Buffers;
using System.Runtime.InteropServices;
using System.Text.Json;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>
/// A page whose logic is Rust (native/bale-app; native/bale-native/src/app_abi), by its number: what the host tells it and takes
/// from it. Which pages there are is Rust's to know; what is said to one that is gone goes nowhere. For the UI thread. Only on
/// Windows, like the pages.
/// </summary>
public sealed partial class AppPage(ulong id)
{
    private const string Library = "bale_native";

    public ulong Id => id;

    /// <summary>What a page gets of the host as it goes on screen (window/host.rs's <c>KeptByHost</c>).</summary>
    /// <param name="playback">For a page that starts the player.</param>
    /// <param name="settings">For Settings.</param>
    public static byte[] Attach(AppPlayback? playback = null, PlayerSettings? settings = null) => Json(json =>
    {
        if (playback is null) json.WriteNull("playback");
        else WritePlayback(json, playback);
        if (settings is null)
        {
            json.WriteNull("on_this_xbox");
            return;
        }
        json.WriteStartObject("on_this_xbox");
        json.WriteBoolean("uses_xbox_captions", settings.UsesXboxCaptions);
        json.WriteString("buffering_quality_mode", settings.BufferingQuality is { } mode ? BufferingQualityModes.Wire(mode) : null);
        json.WriteEndObject();
    });

    /// <summary>
    /// Tells the page what happened (host.rs's <c>Told</c>). It ignores what comes while it is not on screen, and logs what it
    /// doesn't know.
    /// </summary>
    /// <param name="write">Writes the event's members.</param>
    public unsafe void Tell(string what, Action<Utf8JsonWriter>? write = null)
    {
        var told = Told(what, write);
        fixed (byte* json = told) _ = bale_app_tell(Id, json, (nuint)told.Length);
    }

    internal static byte[] Told(string what, Action<Utf8JsonWriter>? write = null) => Json(json =>
    {
        json.WriteString("event", what);
        write?.Invoke(json);
    });

    private static byte[] Json(Action<Utf8JsonWriter> write)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(buffer))
        {
            json.WriteStartObject();
            write(json);
            json.WriteEndObject();
        }
        return buffer.WrittenSpan.ToArray();
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_app_tell(ulong page, byte* json, nuint length);
}

/// <summary>What Settings shows and the player reads too.</summary>
/// <param name="UsesXboxCaptions">Subtitles look as the console's captions.</param>
/// <param name="BufferingQuality">The mode this profile had the last time the server gave it.</param>
public sealed record PlayerSettings(bool UsesXboxCaptions, BufferingQualityMode? BufferingQuality);
