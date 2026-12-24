using System.Text.Json;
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

    /// <summary>What the player reads of one of its files; null for one it doesn't list.</summary>
    public PlayedFile? PlayedFile(string? fileId) => Ask("file", FileName(fileId), BaleCoreJson.Default.PlayedFile);

    /// <summary>The markers the title itself names for one of its files.</summary>
    public MarkerTimeline FileMarkers(string? fileId)
    {
        using var markers = Edit("markers", null, FileName(fileId));
        return new(BaleCoreSkipMarkers.bale_core_page_markers(markers));
    }

    /// <summary>A question whose argument object <paramref name="write"/> fills (see BaleCoreArgs).</summary>
    public TResult? Ask<TResult>(string name, Action<Utf8JsonWriter> write, JsonTypeInfo<TResult> resultType) =>
        Ask(name, BaleCoreArgs.Object(write), resultType);

    private static byte[] FileName(string? fileId) => JsonSerializer.SerializeToUtf8Bytes(fileId, BaleCoreJson.Default.String);
}

internal sealed record PageTitleOptions(string Server);

/// <summary>The file a start names, or why there is none.</summary>
/// <param name="ManagesDynamicRange">The console tone-maps this file for the display (tone_map.rs <c>can_manage</c>).</param>
/// <param name="Refused">"picked_file_gone" or "nothing_playable".</param>
internal sealed record TitleStartFile(string? FileId, bool ManagesDynamicRange, string? Refused);
