using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Native;

/// <summary>What a title answers (native/bale-core/src/catalog/title/questions.rs).</summary>
internal sealed unsafe partial class BaleCorePage
{
    /// <summary>A title from an answer in the server's form (GET /items/{id}).</summary>
    public static BaleCorePage OpenTitle(ReadOnlySpan<byte> answer, string server) =>
        Open("title", JsonSerializer.SerializeToUtf8Bytes(new PageTitleOptions(server), BaleCoreJson.Default.PageTitleOptions), answer);

    /// <summary>What C# keeps of the title.</summary>
    public ItemDetail Detail() => Ask("detail", "null"u8, BaleCoreApiJson.Default.ItemDetail)! with { Files = new TitleFiles(this) };

    /// <summary>It lists this file.</summary>
    public bool HasFile(string fileId) => Ask("file", FileName(fileId), BaleCoreJson.Default.Boolean);

    /// <summary>Its files as bale-cli prints them.</summary>
    public string[] Files() => Ask("files", "null"u8, BaleCoreJson.Default.StringArray)!;

    /// <summary>A question whose argument object <paramref name="write"/> fills (see BaleCoreArgs).</summary>
    public TResult? Ask<TResult>(string name, Action<Utf8JsonWriter> write, JsonTypeInfo<TResult> resultType) =>
        Ask(name, BaleCoreArgs.Object(write), resultType);

    private static byte[] FileName(string? fileId) => JsonSerializer.SerializeToUtf8Bytes(fileId, BaleCoreJson.Default.String);
}

internal sealed record PageTitleOptions(string Server);

/// <summary>Of what a start sends (title_choice/chosen.rs <c>Launch</c>), what C# reads.</summary>
/// <param name="StartsOver">The saved position belongs to another edition or part.</param>
[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Skip)]
internal sealed record PlaybackLaunch(bool StartsOver);

/// <summary>The file a start names, or why there is none.</summary>
/// <param name="ManagesDynamicRange">The console tone-maps this file for the display (tone_map.rs <c>can_manage</c>).</param>
/// <param name="Refused">"picked_file_gone" or "nothing_playable".</param>
internal sealed record TitleStartFile(string? FileId, bool ManagesDynamicRange, string? Refused);
