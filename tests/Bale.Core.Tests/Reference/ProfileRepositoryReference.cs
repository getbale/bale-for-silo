using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Profiles;
using Microsoft.Kiota.Abstractions;
using Microsoft.Kiota.Http.HttpClientLibrary.Middleware.Options;
using Profile = Bale.Core.Api.Models.Profile;
using ProfileCreate = Bale.Core.Api.Models.ProfileCreate;
using UserLibrary = Bale.Core.Api.Models.UserLibrary;

namespace Bale.Core.Tests.Reference;

/// <summary>
/// ProfileRepository as it was on the generated client. A profile's changes take a generated model here, whose JSON is what
/// the server was sent (<see cref="ProfilePatchReference"/>).
/// </summary>
internal sealed class ProfileRepositoryReference
{
    private readonly SiloApiClient _api;
    private readonly Func<long> _accountGeneration;
    private readonly Action<string> _deleted;
    public ProfileRepositoryReference(SiloApiClient api, Func<long> accountGeneration, Action<string> deleted)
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
        var collection = await _api.Api.V2.Profiles.GetAsync(config => config.Options.Add(new ActingProfileOption(ProfileRequestOption.AccountKeepingProof())),
            cancellationToken).ConfigureAwait(false);
        MaxProfiles = collection?.MaxProfiles;
        return collection?.Items ?? [];
    }

    /// <summary>The account's profile limit from the last list (<c>max_profiles</c>); null when not sent.</summary>
    public long? MaxProfiles { get; private set; }

    public async Task<IReadOnlyList<UserLibrary>> ListLibrariesAsync(CancellationToken cancellationToken = default)
    {
        var generation = _accountGeneration();
        var response = await _api.Api.V2.User.Libraries.GetAsync(config =>
            config.Options.Add(new ActingProfileOption(new(isCurrent: () => generation == _accountGeneration()))), cancellationToken).ConfigureAwait(false);
        return response?.Items?.OrderBy(library => library.SortOrder).ToArray() ?? [];
    }

    public async Task<string?> VerifyPinAsync(string profileId, string pin, CancellationToken cancellationToken = default)
    {
        var generation = _accountGeneration();
        var verification = await _api.Api.V2.Profiles[profileId].VerifyPin.PostAsync(new ProfilePINCheck { Pin = pin }, config =>
            config.Options.Add(new ActingProfileOption(new(isCurrent: () => generation == _accountGeneration()))), cancellationToken).ConfigureAwait(false);
        cancellationToken.ThrowIfCancellationRequested();
        if (generation != _accountGeneration()) throw new OperationCanceledException("The profile management account changed.");
        return verification is { Valid: true, ProfileToken.Length: > 0 } && !string.IsNullOrWhiteSpace(verification.ProfileToken)
            ? verification.ProfileToken : null;
    }

    public Task<Profile> CreateAsync(ProfileCreate payload, CancellationToken cancellationToken = default) =>
        Management.RunAsync(async (id, token, generation) => await _api.Api.V2.Profiles.PostAsync(payload,
            config => Configure(config, id, token, generation), cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidDataException("Failed to create profile"), cancellationToken);

    public Task<Profile> UpdateAsync(string profileId, ProfilePatchReference payload, CancellationToken cancellationToken = default) =>
        Management.RunAsync(async (id, token, generation) => await _api.Api.V2.Profiles[profileId].PatchAsync(payload,
            config => Configure(config, id, token, generation), cancellationToken).ConfigureAwait(false)
            ?? throw new InvalidDataException("Failed to update profile"), cancellationToken);

    public async Task DeleteAsync(string profileId, CancellationToken cancellationToken = default)
    {
        await Management.RunAsync(async (id, token, generation) =>
        {
            await _api.Api.V2.Profiles[profileId].DeleteAsync(config => Configure(config, id, token, generation), cancellationToken).ConfigureAwait(false);
            return true;
        }, cancellationToken).ConfigureAwait(false);
        // TvProfileSelectionViewModel.kt: clear a deleted selected profile before reloading the grid.
        _deleted(profileId);
    }

    private void Configure<T>(RequestConfiguration<T> config, string id, string? token, long generation) where T : class, new()
    {
        config.Options.Add(new ActingProfileOption(new(id, token, () => generation == _accountGeneration())));
        config.Options.Add(new RetryHandlerOption { MaxRetry = 0 });
    }
}

/// <summary>ProfilePatch as it was: a generated model with explicit nulls.</summary>
internal sealed class ProfilePatchReference : ProfileUpdate
{
    public bool ClearPin { get; init; }
    public bool ClearRating { get; init; }
    public override void Serialize(Microsoft.Kiota.Abstractions.Serialization.ISerializationWriter writer)
    {
        base.Serialize(writer);
        if (ClearPin) writer.WriteNullValue("pin");
        if (ClearRating) writer.WriteNullValue("max_content_rating");
    }
}
