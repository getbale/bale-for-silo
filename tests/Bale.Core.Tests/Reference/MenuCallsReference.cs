using System.Net;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Connection;
using Bale.Core.Profiles;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// The menus' own requests as they were in C#: <c>SiloClient.ReadCardOverlaysAsync</c>, and <c>BrowseFeed</c>'s through the
/// generated client.
/// </summary>
internal sealed class MenuCallsReference(SiloClientReference client) : IMenuCalls
{
    public async Task<object?> CardOverlaysAsync()
    {
        var scope = client.ProfileId is { } profile ? client.CaptureProfileScope(profile) : null;
        var config = ReadOverlayJsonAsync("settings/overlay-config", scope);
        var effective = scope is null ? Task.FromResult(default(JsonElement))
            : ReadOverlayJsonAsync("settings/values/effective?keys=ui.card_overlays&keys=ui.card_overlays_enabled", scope);

        await Task.WhenAll(config, effective).ConfigureAwait(false);
        scope?.CheckCurrent();
        return CardOverlayPreferences.FromResponses(effective.Result, config.Result).Native;
    }

    private async Task<JsonElement> ReadOverlayJsonAsync(string route, ProfileRequestOption? scope)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, ServerAddress.ToBaseUrl(client.Server) + "/api/v2/" + route);
        request.Headers.Accept.ParseAdd("application/json");
        if (scope is not null)
            request.Options.Set(new HttpRequestOptionsKey<ProfileRequestOption>(typeof(ProfileRequestOption).FullName!), scope);

        using var reply = await SendAsync(request).ConfigureAwait(false);
        if (reply.StatusCode is HttpStatusCode.NotFound or HttpStatusCode.NotImplemented) return default;
        reply.EnsureSuccessStatusCode();
        using var stream = await reply.Content.ReadAsStreamAsync().ConfigureAwait(false);
        using var result = await JsonDocument.ParseAsync(stream).ConfigureAwait(false);
        return result.RootElement.Clone();
    }

    private async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request)
    {
        try
        {
            return await client.Http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead).ConfigureAwait(false);
        }
        catch (AggregateException busy)
        {
            // Kiota's own exception for a server that stays busy; its request adapter isn't asked here.
            throw ServerErrorAdapter.Of(busy);
        }
    }

    public async Task<object?> LibraryTabsAsync()
    {
        var response = await client.Api.Api.V2.User.Libraries.GetAsync().ConfigureAwait(false);
        return LibraryTabs.From((response?.Items ?? []).Select(library =>
            new UserLibrary { Id = library.Id, Name = library.Name, Type = library.Type, SortOrder = library.SortOrder }));
    }

    public async Task<object?> DismissAsync(MediaCard card)
    {
        var dismissal = HomeCardDismissal.For(card)!;
        await client.Api.Api.V2.Home.Dismissals[dismissal.Surface][card.ContentId].PutAsync(new Api.Models.HomeDismissal
        {
            ProgressUpdatedAt = dismissal.Surface == "continue_watching" ? card.ProgressUpdatedAt : null,
            SeriesId = dismissal.Surface == "next_up" ? card.SeriesId : null,
        }).ConfigureAwait(false);
        return "dismissed";
    }
}
