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

    public static JsonTypeInfo<bool> YesOrNo => BaleCoreJson.Default.Boolean;

    public static JsonTypeInfo<ConsoleRav1g> Rav1g => BaleCoreJson.Default.ConsoleRav1g;

    public static JsonTypeInfo<string> Text => BaleCoreJson.Default.String;

    public static JsonTypeInfo<Connection.ClientIdentity> Identity => BaleCoreJson.Default.ClientIdentity;

    public static JsonTypeInfo<DisplayHdr> DisplayHdr => BaleCoreJson.Default.DisplayHdr;

    public static JsonTypeInfo<DisplayVersionMatch> DisplayMatch => BaleCoreJson.Default.DisplayVersionMatch;
}

/// <summary>rav1g.dll in the app's package.</summary>
/// <param name="IsUsable">False too while it is looked at.</param>
/// <param name="Detail">Fixed words for the log and the debug stats.</param>
public sealed record ConsoleRav1g(bool IsPresent, bool IsUsable, string Detail);

/// <summary>What the connected display takes of HDR.</summary>
/// <param name="Evidence">"exact" when its modes could be read, else "unknown".</param>
public sealed record DisplayHdr(HdrCapabilities Hdr, string Evidence);
