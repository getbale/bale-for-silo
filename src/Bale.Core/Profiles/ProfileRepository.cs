using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core.Profiles;

/// <summary>
/// The account's profiles, as ProfileRepository.kt reads them (native/bale-core/src/account_calls/profiles.rs). Checking a
/// PIN and changing profiles is the Rust pages' (native/bale-core/src/household.rs).
/// </summary>
public sealed class ProfileRepository
{
    private readonly BaleCoreApi _api;

    internal ProfileRepository(BaleCoreApi api) => _api = api;

    public async Task<IReadOnlyList<Profile>> ListAsync(CancellationToken cancellationToken = default)
    {
        // The list belongs to the account, and the server answers 404 not_found when a request names a deleted
        // profile, so this read names none (APIv2Client.swift householdProfileList, Apple b5c73e3a).
        var list = await _api.CallAsync("profiles.list", BaleCoreApiJson.Default.ProfileList, cancellationToken,
            profile: ProfileRequestOption.AccountKeepingProof()).ConfigureAwait(false);
        MaxProfiles = list.MaxProfiles;
        return list.Profiles;
    }

    /// <summary>The account's profile limit from the last list (<c>max_profiles</c>); null when not sent.</summary>
    public long? MaxProfiles { get; private set; }
}
