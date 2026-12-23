using Bale.Core.Connection;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions;
using Problem = Bale.Core.Api.Models.Problem;

namespace Bale.Core.Profiles;

public interface IProfileRepository
{
    HouseholdManagementSession Management { get; }
    Task<IReadOnlyList<Profile>> ListAsync(CancellationToken cancellationToken = default);
    Task<IReadOnlyList<UserLibrary>> ListLibrariesAsync(CancellationToken cancellationToken = default);
    Task<string?> VerifyPinAsync(string profileId, string pin, CancellationToken cancellationToken = default);
    Task<Profile> CreateAsync(ProfileCreate payload, CancellationToken cancellationToken = default);
    Task<Profile> UpdateAsync(string profileId, ProfilePatch payload, CancellationToken cancellationToken = default);
    Task DeleteAsync(string profileId, CancellationToken cancellationToken = default);
}

/// <summary>
/// ProfileRepository.kt / ProfileApi.kt: v2 mutations as the ephemeral primary; account-only PIN and library reads. The
/// requests are in native/bale-core/src/account_calls/profiles.rs.
/// </summary>
public sealed class ProfileRepository : IProfileRepository
{
    private readonly BaleCoreApi _api;
    private readonly Func<long> _accountGeneration;
    private readonly Action<string> _deleted;
    internal ProfileRepository(BaleCoreApi api, Func<long> accountGeneration, Action<string> deleted)
    {
        _api = api;
        _accountGeneration = accountGeneration;
        _deleted = deleted;
        Management = new(VerifyPinAsync, accountGeneration);
    }
    public HouseholdManagementSession Management { get; }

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

    public async Task<IReadOnlyList<UserLibrary>> ListLibrariesAsync(CancellationToken cancellationToken = default)
    {
        var generation = _accountGeneration();
        return await _api.CallAsync("account.libraries", BaleCoreApiJson.Default.UserLibraryArray, cancellationToken,
            profile: new(isCurrent: () => generation == _accountGeneration())).ConfigureAwait(false) ?? [];
    }

    public async Task<string?> VerifyPinAsync(string profileId, string pin, CancellationToken cancellationToken = default)
    {
        var generation = _accountGeneration();
        var proof = await _api.CallAsync("profiles.verify_pin", BaleCoreApiJson.Default.String, cancellationToken, arguments =>
        {
            arguments.WriteString("id", profileId);
            arguments.WriteString("pin", pin);
        }, new(isCurrent: () => generation == _accountGeneration())).ConfigureAwait(false);
        cancellationToken.ThrowIfCancellationRequested();
        if (generation != _accountGeneration()) throw new OperationCanceledException("The profile management account changed.");
        return proof;
    }

    public Task<Profile> CreateAsync(ProfileCreate payload, CancellationToken cancellationToken = default) =>
        Management.RunAsync(async (id, token, generation) => await _api.CallAsync("profiles.create", BaleCoreApiJson.Default.Profile, cancellationToken,
            arguments => arguments.WriteString("body", payload.ToJson()), As(id, token, generation)).ConfigureAwait(false)
            ?? throw new InvalidDataException("Failed to create profile"), cancellationToken);

    public Task<Profile> UpdateAsync(string profileId, ProfilePatch payload, CancellationToken cancellationToken = default) =>
        Management.RunAsync(async (id, token, generation) => await _api.CallAsync("profiles.update", BaleCoreApiJson.Default.Profile, cancellationToken,
            arguments =>
            {
                arguments.WriteString("id", profileId);
                arguments.WriteString("body", payload.ToJson());
            }, As(id, token, generation)).ConfigureAwait(false)
            ?? throw new InvalidDataException("Failed to update profile"), cancellationToken);

    public async Task DeleteAsync(string profileId, CancellationToken cancellationToken = default)
    {
        await Management.RunAsync(async (id, token, generation) =>
        {
            await _api.RunAsync("profiles.delete", cancellationToken, arguments => arguments.WriteString("id", profileId),
                As(id, token, generation)).ConfigureAwait(false);
            return true;
        }, cancellationToken).ConfigureAwait(false);
        // TvProfileSelectionViewModel.kt: clear a deleted selected profile before reloading the grid.
        _deleted(profileId);
    }

    /// <summary>The profile that manages the others, for as long as its account is signed in.</summary>
    private ProfileRequestOption As(string id, string? token, long generation) => new(id, token, () => generation == _accountGeneration());

    /// <summary>
    /// TvProfileSelectionViewModel.kt (65664d7ce): the TV has no form for a temporary password, so it
    /// says where to change it.
    /// </summary>
    public const string PasswordChangeRequiredMessage =
        "Your password needs to be reset. Use the Silo mobile app or website to set a new one, then come back.";

    /// <summary>
    /// The server's 403 <c>password_change_required</c>: the account holds a temporary password, and
    /// until it changes every route but the account read, the password change and sign-out refuses.
    /// </summary>
    public static bool IsPasswordChangeRequired(Exception error) => error switch
    {
        Problem { Type: { } type } => type.EndsWith("/password_change_required", StringComparison.Ordinal),
        ApiException { ResponseStatusCode: 403 } api => api.Message.Contains("password_change_required", StringComparison.Ordinal),
        _ => false,
    };

    public static string ErrorMessage(Exception error, string fallback) => error switch
    {
        HttpRequestException => "Network error. Please try again.",
        _ when IsPasswordChangeRequired(error) => PasswordChangeRequiredMessage,
        Problem { Detail: { Length: > 0 } detail } => detail,
        Problem { Title: { Length: > 0 } title } => title,
        _ => fallback,
    };
}
