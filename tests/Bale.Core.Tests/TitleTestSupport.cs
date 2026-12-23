using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions.Serialization;
using Microsoft.Kiota.Serialization.Json;

namespace Bale.Core.Tests;

/// <summary>Titles loaded as the app loads them: a server on this machine answers, and Rust reads the answer.</summary>
internal static class TitleTestSupport
{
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

    /// <summary>A model in the server's own JSON.</summary>
    public static string Json(IParsable model)
    {
        using var writer = new JsonSerializationWriter();
        writer.WriteObjectValue(null, model);
        using var reader = new StreamReader(writer.GetSerializedContent());
        return reader.ReadToEnd();
    }
}
