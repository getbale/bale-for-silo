// The C# original of finding a cast credit's person, before the Rust port (docs/rust-port.md,
// "Page data"), for differential tests only: PersonFeed.ResolveAsync.
using Bale.Core.Api;
using Bale.Core.Detail;
using Microsoft.Kiota.Abstractions;

namespace Bale.Core.Tests.Reference;

internal sealed class PeopleReference(SiloApiClient api)
{
    public static PeopleReference Of(SiloClient client) => new(GeneratedClient.Of(client));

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
