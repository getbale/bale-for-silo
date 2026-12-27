// The C# original of the people Search finds, before the Rust port (docs/rust-port.md,
// "Page data"), for differential tests only: BrowseFeed.SearchPeopleAsync and PersonFeed.ResolveAsync.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Catalog;
using Bale.Core.Api.Api.V2.Catalog.People;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

internal sealed class PeopleReference(SiloApiClient api, BrowseFeed browse)
{
    public static PeopleReference Of(SiloClient client) => new(GeneratedClient.Of(client), client.Browse);

    /// <summary>
    /// SearchPeople.kt gates every lookup on people_media_scope; old servers otherwise leak people
    /// outside the viewer's libraries. A slow/failed people lookup never fails the title search.
    /// </summary>
    public async Task<IReadOnlyList<SearchPerson>> SearchPeopleAsync(string query, string? type = null,
        bool showAudiobooks = false, CancellationToken cancellationToken = default)
    {
        query = query.Trim();
        if (query.Length == 0)
        {
            return [];
        }

        try
        {
            var capabilities = await api.Api.V2.Catalog.Search.Capabilities.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            if (capabilities?.PeopleMediaScope != true)
            {
                return [];
            }

            GetMedia_scopeQueryParameterType[] scopes = type switch
            {
                "movie" => [GetMedia_scopeQueryParameterType.Movie],
                "series" => [GetMedia_scopeQueryParameterType.Series],
                "audiobook" => [GetMedia_scopeQueryParameterType.Audiobook],
                _ when showAudiobooks => [GetMedia_scopeQueryParameterType.Video, GetMedia_scopeQueryParameterType.Audiobook],
                _ => [GetMedia_scopeQueryParameterType.Video],
            };
            var lists = await Task.WhenAll(scopes.Select(scope => SearchPeopleScopeAsync(query, scope, cancellationToken))).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            return MergePeople(query, lists.OfType<IReadOnlyList<SearchPerson>>().ToList());
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch
        {
            return [];
        }
    }

    private async Task<IReadOnlyList<SearchPerson>?> SearchPeopleScopeAsync(string query, GetMedia_scopeQueryParameterType scope, CancellationToken cancellationToken)
    {
        try
        {
            var response = await api.Api.V2.Catalog.People.GetAsync(config =>
            {
                config.QueryParameters.Q = query;
                config.QueryParameters.MediaScope = scope;
                config.QueryParameters.Limit = 20;
            }, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            // CatalogV2Api.kt refuses partial envelopes on this bounded, non-pageable endpoint.
            if (response?.Page?.HasMore == true || !string.IsNullOrWhiteSpace(response?.Page?.NextCursor))
            {
                return null;
            }

            return (response?.Items ?? []).Where(person => !string.IsNullOrEmpty(person.Id))
                .Select(person => new SearchPerson(person.Id!, person.Name ?? string.Empty, browse.Resolve(person.PhotoUrl))).ToList();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch
        {
            return null;
        }
    }

    private static IReadOnlyList<SearchPerson> MergePeople(string query, IReadOnlyList<IReadOnlyList<SearchPerson>> lists)
    {
        // SearchPeople.kt keeps a single scope's server ranking; multiple scopes rank exact names,
        // then name and numeric person ID, and deduplicate before taking the 20-card TV limit.
        if (lists.Count == 1)
        {
            return lists[0].Take(20).ToList();
        }

        return lists.SelectMany(list => list).DistinctBy(person => person.Id)
            .OrderBy(person => !person.Name.Trim().Equals(query.Trim(), StringComparison.OrdinalIgnoreCase))
            .ThenBy(person => person.Name, StringComparer.OrdinalIgnoreCase)
            .ThenBy(person => long.TryParse(person.Id, NumberStyles.None, CultureInfo.InvariantCulture, out var id) ? id : long.MaxValue)
            .ThenBy(person => person.Id, StringComparer.Ordinal)
            .Take(20).ToList();
    }

    /// <summary>TvItemDetailViewModel.openPerson can resolve older cast credits by name; unresolved credits remain harmless.</summary>
    public async Task<string?> ResolveAsync(CastMember member, CancellationToken cancellationToken = default)
    {
        if (!string.IsNullOrWhiteSpace(member.PersonId))
        {
            return member.PersonId;
        }

        try
        {
            var people = await api.Api.V2.Catalog.People.GetAsync(config =>
            {
                config.QueryParameters.Q = member.Name;
                config.QueryParameters.Limit = 20;
            }, cancellationToken).ConfigureAwait(false);
            if (people?.Page?.HasMore == true || !string.IsNullOrWhiteSpace(people?.Page?.NextCursor))
            {
                return null;
            }

            return (people?.Items?.FirstOrDefault(person => string.Equals(person.Name, member.Name, StringComparison.OrdinalIgnoreCase))
                ?? people?.Items?.FirstOrDefault())?.Id;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            throw;
        }
        catch
        {
            return null;
        }
    }
}
