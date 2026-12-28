using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>
/// What the app's C# side asks Rust of this console, and the answers (native/bale-native/src/console/questions.rs). The same samples
/// hold both sides to it (ConsoleFactsTests).
/// </summary>
public static class ConsoleAnswer
{
    /// <summary>The question with this name, and what it says besides.</summary>
    public static byte[] Question(string ask, Action<Utf8JsonWriter>? more = null)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteString("ask", ask);
            more?.Invoke(json);
            json.WriteEndObject();
        }
        return stream.ToArray();
    }

    /// <summary>What a start tells the server.</summary>
    /// <param name="rav1g">It may play AV1 on rav1g.</param>
    /// <param name="hardwareOnlyAbove1080p">The viewer's setting Hardware Decoding is 4K Only.</param>
    public static byte[] ClaimsQuestion(bool rav1g, bool hardwareOnlyAbove1080p) => Question("claims", json =>
    {
        json.WriteBoolean("rav1g", rav1g);
        json.WriteBoolean("hardware_only_above_1080p", hardwareOnlyAbove1080p);
    });

    public static JsonTypeInfo<ConsoleClaims> Claims => BaleCoreJson.Default.ConsoleClaims;

    /// <summary>Null: they aren't known, or there are none.</summary>
    public static JsonTypeInfo<HardwareDecodeLimits> Decoders => BaleCoreJson.Default.HardwareDecodeLimits;

    public static JsonTypeInfo<bool> YesOrNo => BaleCoreJson.Default.Boolean;

    public static JsonTypeInfo<ConsoleRav1g> Rav1g => BaleCoreJson.Default.ConsoleRav1g;

    public static JsonTypeInfo<ConsoleStage> Stage => BaleCoreJson.Default.ConsoleStage;

    public static JsonTypeInfo<int?> Number => BaleCoreJson.Default.NullableInt32;

    public static JsonTypeInfo<string> Text => BaleCoreJson.Default.String;

    public static JsonTypeInfo<Connection.ClientIdentity> Identity => BaleCoreJson.Default.ClientIdentity;

    public static JsonTypeInfo<DisplayHdr> DisplayHdr => BaleCoreJson.Default.DisplayHdr;

    /// <summary>Null: it can't be read.</summary>
    public static JsonTypeInfo<ConsoleDisplaySize> DisplaySize => BaleCoreJson.Default.ConsoleDisplaySize;

    /// <summary>Null: it can't be read.</summary>
    public static JsonTypeInfo<Settings.SystemCaptionStyle> CaptionStyle => BaleCoreJson.Default.SystemCaptionStyle;

    public static JsonTypeInfo<DisplayVersionMatch> DisplayMatch => BaleCoreJson.Default.DisplayVersionMatch;
}

/// <summary>What a start tells the server of this console.</summary>
/// <param name="SoftwareVideo">The console decodes video in software.</param>
/// <param name="Rav1g">They have rav1g's AV1 entry.</param>
public sealed record ConsoleClaims(DeviceCapabilities Capabilities, bool SoftwareVideo, bool Rav1g);

/// <summary>rav1g.dll in the app's package.</summary>
/// <param name="IsUsable">False too while it is looked at.</param>
/// <param name="Detail">Fixed words for the log and the debug stats.</param>
public sealed record ConsoleRav1g(bool IsPresent, bool IsUsable, string Detail);

/// <summary>What the console's tone map (bale_gpu.dll) can do.</summary>
/// <param name="P010">10-bit SDR.</param>
/// <param name="Downscale">It scales to a smaller picture.</param>
/// <param name="SdrDownscale">SDR too, from 8 bits as well.</param>
/// <param name="DitheredNv12">Its 8-bit picture is dithered.</param>
public sealed record ConsoleStage(bool IsAvailable, bool P010, bool Downscale, bool SdrDownscale, bool DitheredNv12);

/// <summary>In raw pixels.</summary>
public sealed record ConsoleDisplaySize(int Width, int Height);

/// <summary>What the connected display takes of HDR.</summary>
/// <param name="Evidence">"exact" when its modes could be read, else "unknown".</param>
public sealed record DisplayHdr(HdrCapabilities Hdr, string Evidence);
