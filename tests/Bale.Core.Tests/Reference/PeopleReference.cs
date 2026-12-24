// The C# originals of the people Search finds and of the Person page's header, before the Rust port (docs/rust-port.md,
// "Page data"), for differential tests only: BrowseFeed.SearchPeopleAsync, PersonFeed and PersonProfile.
using System.Globalization;
using Bale.Core.Api;
using Bale.Core.Api.Api.V2.Catalog;
using Bale.Core.Api.Api.V2.Catalog.People;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.People;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

/// <summary>PersonHeader in TvPersonDetailScreen.kt; no homepage/provider badges are shown on TV.</summary>
internal sealed record PersonProfile(string Id, string Name, Uri? PhotoUrl, string? Bio, DateOnly? BirthDate, DateOnly? DeathDate, string? Birthplace)
{
    public IReadOnlyList<string> Metadata(DateOnly today)
    {
        var badges = new List<string>();
        var english = CultureInfo.GetCultureInfo("en-US");
        if (BirthDate is { } birth)
        {
            badges.Add("Born " + birth.ToString("MMM d, yyyy", english));
        }

        var age = Age(BirthDate, DeathDate ?? today);
        if (DeathDate is { } death)
        {
            badges.Add("Died " + death.ToString("MMM d, yyyy", english) + (age is null ? string.Empty : $" (age {age})"));
        }
        else if (age is not null)
        {
            badges.Add($"{age} years old");
        }

        if (!string.IsNullOrWhiteSpace(Birthplace))
        {
            badges.Add(Birthplace.Trim());
        }

        return badges;
    }

    private static int? Age(DateOnly? birthDate, DateOnly end)
    {
        if (birthDate is not { } birth)
        {
            return null;
        }

        var age = end.Year - birth.Year;
        if (end.Month < birth.Month || (end.Month == birth.Month && end.Day < birth.Day))
        {
            age--;
        }

        return age >= 0 ? age : null;
    }

    /// <summary>cleanPersonBio strips TMDB's Wikipedia attribution and trailing truncation markers, not genuine sentence punctuation.</summary>
    public static string? CleanBio(string? raw)
    {
        var text = raw?.Trim() ?? string.Empty;
        var attribution = text.IndexOf("Description above from the Wikipedia", StringComparison.OrdinalIgnoreCase);
        if (attribution > 0)
        {
            text = text[..attribution].Trim();
        }

        if (text.EndsWith('…') || text.EndsWith("...", StringComparison.Ordinal))
        {
            var end = text.Length;
            while (end > 0 && (text[end - 1] is '.' or '…' || char.IsWhiteSpace(text[end - 1])))
            {
                end--;
            }

            text = text[..end];
            if (text.Length > 0 && char.IsLetterOrDigit(text[^1]))
            {
                text += ".";
            }
        }

        return text.Length > 0 ? text : null;
    }
}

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

    public async Task<PersonProfile> ProfileAsync(string personId, CancellationToken cancellationToken = default)
    {
        var person = await api.Api.V2.Catalog.People[personId].GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidDataException("The server returned no person.");
        return new PersonProfile(person.Id ?? personId, person.Name ?? string.Empty, browse.Resolve(person.PhotoUrl),
            PersonProfile.CleanBio(person.Bio), Date(person.BirthDate), Date(person.DeathDate), person.Birthplace);
    }

    /// <summary>
    /// Both the viewer's libraries and the person's nonzero type totals gate optional chips; failed probes retain chips.
    /// Audiobooks also needs <paramref name="showAudiobooks"/> (Settings › General › Show Audiobooks), without which
    /// its type isn't probed (TvPersonDetailViewModel.kt showAudiobooksProvider).
    /// </summary>
    public async Task<IReadOnlyList<PersonMediaFilter>> FiltersAsync(string personId, bool showAudiobooks = true,
        CancellationToken cancellationToken = default)
    {
        var libraryTask = LibraryTypesAsync(cancellationToken);
        var probes = PersonMediaFilter.Choices
            .Where(filter => filter.Type is not null && (showAudiobooks || filter != PersonMediaFilter.Audiobooks)).Select(async filter =>
        {
            try
            {
                var page = await api.Api.V2.Catalog.GetAsync(config =>
                {
                    config.QueryParameters.Source = GetSourceQueryParameterType.Person;
                    config.QueryParameters.PersonId = personId;
                    config.QueryParameters.Type = filter.Type;
                    config.QueryParameters.Limit = 1;
                }, cancellationToken).ConfigureAwait(false);
                return (Filter: filter, HasContent: page?.Total != 0);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch
            {
                return (Filter: filter, HasContent: true);
            }
        });
        var results = await Task.WhenAll(probes).ConfigureAwait(false);
        var libraries = await libraryTask.ConfigureAwait(false);
        return PersonMediaFilter.Choices.Where(filter =>
            (filter.Type is null || results.Any(result => result.Filter == filter && result.HasContent))
            && (filter != PersonMediaFilter.Audiobooks || libraries is null || libraries.Any(type => type is "audiobook" or "audiobooks"))
            && (filter != PersonMediaFilter.Music || libraries is null || libraries.Any(type => type is "music" or "audio"))).ToList();
    }

    private async Task<IReadOnlyList<string>?> LibraryTypesAsync(CancellationToken cancellationToken)
    {
        try
        {
            var libraries = await api.Api.V2.User.Libraries.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            return libraries?.Items?.Select(library => (library.Type ?? string.Empty).ToLowerInvariant()).ToList();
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

    private static DateOnly? Date(Date? date) => date is { } value ? new DateOnly(value.Year, value.Month, value.Day) : null;
}
