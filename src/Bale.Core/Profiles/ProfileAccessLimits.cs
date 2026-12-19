using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Profiles;

/// <summary>
/// ProfileAccessLimits.kt: Child fills untouched defaults; disabling Child clears the visible limits. The rules are in
/// native/bale-core/src/profile_form.rs.
/// </summary>
public sealed record ProfileAccessLimits
{
    public bool IsChild { get; init; }
    public string? MaxContentRating { get; init; }
    public bool LibraryRestrictionsEnabled { get; init; }
    public IReadOnlySet<string> AllowedLibraryIds { get; init; } = new HashSet<string>();
    public bool RatingTouched { get; init; }
    public bool LibrariesTouched { get; init; }

    public ProfileAccessLimits WithChild(bool child)
    {
        var change = BaleCoreProfiles.WithChild(this, child);
        return change.Reset ? new() : this with
        {
            IsChild = true,
            MaxContentRating = change.MaxContentRating,
            LibraryRestrictionsEnabled = change.LibraryRestrictionsEnabled,
            AllowedLibraryIds = change.ClearLibraries ? new HashSet<string>() : AllowedLibraryIds,
        };
    }

    public ProfileAccessLimits WithRating(string? rating) => this with { MaxContentRating = rating, RatingTouched = true };
    public ProfileAccessLimits WithRestrictions(bool enabled) => this with { LibraryRestrictionsEnabled = enabled, LibrariesTouched = true };
    public ProfileAccessLimits WithLibrary(string id, bool allowed)
    {
        var ids = new HashSet<string>(AllowedLibraryIds);
        if (allowed) ids.Add(id); else ids.Remove(id);
        return this with { AllowedLibraryIds = ids, LibrariesTouched = true };
    }

    public bool AllowlistChangedFrom(ProfileAccessLimits loaded) => BaleCoreProfiles.AllowlistChanged(this, loaded);

    public bool NeedsLibrary(ProfileAccessLimits? loaded = null, IReadOnlySet<string>? assignable = null) =>
        BaleCoreProfiles.NeedsLibrary(this, loaded, assignable);

    public static ProfileAccessLimits From(Profile profile) => new()
    {
        IsChild = profile.IsChild == true,
        MaxContentRating = string.IsNullOrEmpty(profile.MaxContentRating) ? null : profile.MaxContentRating,
        LibraryRestrictionsEnabled = profile.LibraryRestrictionsEnabled == true,
        AllowedLibraryIds = new HashSet<string>(profile.AllowedLibraryIds ?? []),
    };

    public static IReadOnlyList<string> Ratings { get; } = BaleCoreProfiles.Ratings();
    public static IReadOnlyList<string?> RatingOptions(string? current) => BaleCoreProfiles.RatingOptions(current);
    public static string RatingCaption(string? ceiling) => BaleCoreProfiles.RatingCaption(ceiling);
    public static bool UnderCeiling(string rating, string? ceiling) => Ratings.Contains(rating)
        && (ceiling is null || Ratings.ToList().IndexOf(rating) < Ratings.ToList().IndexOf(ceiling));
}
