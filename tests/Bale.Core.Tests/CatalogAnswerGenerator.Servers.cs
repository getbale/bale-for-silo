using System.Text.Json.Nodes;

namespace Bale.Core.Tests;

// What a server tells everyone.
internal sealed partial class CatalogAnswerGenerator
{
    /// <summary>An answer that fits every question: the API's contract, the set-up, sign-ups, identity and branding, and Jellyfin's.</summary>
    public LoopbackApiAnswer ServerAnswer()
    {
        if (Chance(8)) return Pick<LoopbackApiAnswer>(new(404, "404 page not found", "text/plain"), new(200, "<html>", "text/html"), LoopbackApiAnswer.Lost);
        var answer = new JsonObject();
        Set(answer, "api_major", 95, () => Pick(2, 2, 2, 2, 1, 3));
        Set(answer, "server_version", 95, () => Pick("1f11c118", "1f11c118+dirty", "unavailable", "", "a b", "ü", new string('x', 64), new string('x', 65)));
        Set(answer, "contract_digest", 98, () => Text());
        Set(answer, "links", 98, () =>
        {
            var links = new JsonObject();
            foreach (var name in new[] { "openapi", "capabilities" }) Set(links, name, 98, () => Text());
            return links;
        });
        Set(answer, "needs_setup", 85, () => Pick(true, false, false));
        Set(answer, "enabled", 80, () => Pick(true, false));
        foreach (var name in new[] { "server_id", "server_name", "accent_color", "detail" }) Set(answer, name, 85, () => Text());
        // No text with a colon: .NET takes "One: Two" for a file's name, Rust for an address that isn't the server's.
        Set(answer, "mark_url", 85, () => Pick("/mark?v=1", " assets/mark.png ", "https://elsewhere.example/mark.png", "data:image/png;base64,AAAA",
            Text().Replace(':', '.')));
        Set(answer, "type", 40, () => Pick("https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint", "https://siloserver.org/docs/api/v2/problems/not_found"));
        Set(answer, "LoginDisclaimer", 40, () => Pick("Silo provides Jellyfin-compatible app support", "Welcome", ""));
        return new(Pick(200, 200, 200, 200, 201, 404, 401, 429, 503), answer.ToJsonString(),
            Pick("application/json", "application/problem+json", "application/problem+json; charset=utf-8", null));
    }
}
