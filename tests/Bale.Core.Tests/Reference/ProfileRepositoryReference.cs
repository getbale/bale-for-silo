using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Profile = Bale.Core.Api.Models.Profile;

namespace Bale.Core.Tests.Reference;

/// <summary>ProfileRepository as it was on the generated client.</summary>
internal sealed class ProfileRepositoryReference(SiloApiClient api)
{
    public async Task<IReadOnlyList<Profile>> ListAsync(CancellationToken cancellationToken = default)
    {
        // The list belongs to the account, and the server answers 404 not_found when a request names a deleted
        // profile, so this read names none (APIv2Client.swift householdProfileList, Apple b5c73e3a).
        var collection = await api.Api.V2.Profiles.GetAsync(config => config.Options.Add(new ActingProfileOption(ProfileRequestOption.AccountKeepingProof())),
            cancellationToken).ConfigureAwait(false);
        MaxProfiles = collection?.MaxProfiles;
        return collection?.Items ?? [];
    }

    /// <summary>The account's profile limit from the last list (<c>max_profiles</c>); null when not sent.</summary>
    public long? MaxProfiles { get; private set; }
}
