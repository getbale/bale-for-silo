using System.Text;
using System.Text.Json;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Microsoft.Kiota.Abstractions.Serialization;
using Microsoft.Kiota.Serialization.Json;

namespace Bale.Core.Tests;

/// <summary>
/// Titles as the app has them: Rust reads the answer of a server, one on this machine or one written here. The generated
/// client's types are how a test writes that answer.
/// </summary>
internal static class TitleTestSupport
{
    private const string Address = "https://silo.example";

    public static ItemDetail Title(CatalogItemDetail item) => ItemDetail.Read(Encoding.UTF8.GetBytes(Json(item)), Address);

    /// <summary>The hero's metadata line of the title's card on a landing.</summary>
    public static HeroMetadata MetadataOnLanding(CatalogItem item)
    {
        var answer = $$"""{"sections":[{"id":"r","title":"Row","section_type":"recently_added","items":[{{Json(item)}}]}]}""";
        using var rows = new LandingRows(BaleCorePage.OpenSections(Encoding.UTF8.GetBytes(answer),
            new(Address, null, true, PageSectionsOptions.EpisodeImagesName(default), null)));
        var line = rows.Card(0, 0)!.Metadata!;
        return new(line.ContentRating, line.Leading, line.Ratings, line.Trailing);
    }

    /// <summary>The files of a title that has these and nothing else.</summary>
    public static TitleFiles Files(params IEnumerable<FileVersion> versions) =>
        new(BaleCorePage.OpenTitle(Encoding.UTF8.GetBytes(Json(new CatalogItemDetail { Versions = [.. versions] })), Address));

    /// <summary>The file that Auto takes among these on a console with this display and these decoders.</summary>
    public static string? AutosFile(IEnumerable<FileVersion> versions, DisplayVersionMatch match) =>
        Files(versions).Ask("start", writer =>
        {
            writer.WriteNull("file");
            writer.WriteNull("edition");
            writer.Record("match", match, BaleCoreJson.Default.DisplayVersionMatch);
            writer.Record("device", ConsoleEvidence.Default, BaleCoreJson.Default.DeviceCapabilities);
        }, BaleCoreJson.Default.TitleStartFile).FileId;

    /// <summary>One of these claims takes the file, as the server matches them (native/bale-core/src/formatting.rs <c>decodes</c>).</summary>
    public static bool Decodes(FileVersion version, IEnumerable<VideoDecodeCapability> claims) => Files(version).Ask("decodes", writer =>
    {
        writer.Text("file", version.FileId);
        writer.Records("claims", claims, BaleCoreJson.Default.VideoDecodeCapability);
    }, BaleCoreJson.Default.Boolean);

    /// <summary>What a start of this file tells the server about its range: that the console maps it for the display.</summary>
    public static bool ManagesDynamicRange(FileVersion version, DeviceCapabilities device) =>
        Files(version).Start(PlaybackSelection.Auto, device).ManagesDynamicRange;

    /// <summary>A track the player saves for <paramref name="owner"/>, as Rust answers it.</summary>
    public static PlayerTrackPreferenceWrite TrackWrite(string owner, AudioPreferenceUpdate audio) =>
        new(owner, PlayerTrackKind.Audio, Element(audio));

    public static PlayerTrackPreferenceWrite TrackWrite(string owner, SubtitlePreferenceUpdate subtitle) =>
        new(owner, PlayerTrackKind.Subtitle, Element(subtitle));

    /// <summary>What the write of a choice sends; null takes the choice back.</summary>
    public static JsonElement? Sent(IParsable? choice) => choice is null ? null : Element(choice);

    public static Task<ItemDetail> LoadedAsync(CatalogItemDetail item) => LoadedAsync(Json(item));

    public static async Task<ItemDetail> LoadedAsync(string json)
    {
        using var server = InOrder(json);
        using var client = GridFeedTests.SignedIn(server);
        return await client.Detail.LoadAsync("title");
    }

    /// <summary>A server that gives these answers one after the other, whatever it is asked.</summary>
    public static LoopbackApiServer InOrder(params string[] answers) => InOrder(answers.Select(json => (200, json)).ToArray());

    public static LoopbackApiServer InOrder(params (int Status, string Json)[] answers)
    {
        var asked = 0;
        return new(_ => Interlocked.Increment(ref asked) is var count && count <= answers.Length ? answers[count - 1]
            : (500, """{"title":"Asked too often"}"""));
    }

    /// <summary>A model of the generated client among the arguments of a native function.</summary>
    public static void Server(this Utf8JsonWriter writer, string name, IParsable? value)
    {
        if (value is null) writer.WriteNull(name);
        else writer.Record(name, Element(value), BaleCoreJson.Default.JsonElement);
    }

    /// <summary>A model in the server's own JSON.</summary>
    public static string Json(IParsable model)
    {
        using var writer = new JsonSerializationWriter();
        writer.WriteObjectValue(null, model);
        using var reader = new StreamReader(writer.GetSerializedContent());
        return reader.ReadToEnd();
    }

    /// <summary>The body of the player's audio write, read as the server reads it.</summary>
    public static AudioPreferenceUpdate AudioBody(PlayerTrackPreferenceWrite write) =>
        Body(write, PlayerTrackKind.Audio, AudioPreferenceUpdate.CreateFromDiscriminatorValue);

    public static SubtitlePreferenceUpdate SubtitleBody(PlayerTrackPreferenceWrite write) =>
        Body(write, PlayerTrackKind.Subtitle, SubtitlePreferenceUpdate.CreateFromDiscriminatorValue);

    private static TBody Body<TBody>(PlayerTrackPreferenceWrite write, PlayerTrackKind kind, ParsableFactory<TBody> read)
        where TBody : IParsable
    {
        Assert.Equal(kind, write.Kind);
        return new JsonParseNode(write.Body).GetObjectValue(read)!;
    }

    private static JsonElement Element(IParsable model)
    {
        using var document = JsonDocument.Parse(Json(model));
        return document.RootElement.Clone();
    }
}
