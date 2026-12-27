namespace Bale.Core.Profiles;

/// <summary>A profile of the account, with what Bale reads of it (native/bale-core/src/account_calls/profiles.rs).</summary>
public sealed class Profile
{
    public string? Id { get; set; }
    public string? Name { get; set; }
    /// <summary>What the profile is saved with (native/bale-core/src/avatar_presets.rs); <see cref="AvatarUrl"/> is the picture.</summary>
    public string? Avatar { get; set; }
    public string? AvatarUrl { get; set; }
    public bool? HasPin { get; set; }
    public bool? IsPrimary { get; set; }
    public bool? IsChild { get; set; }
    public string? MaxContentRating { get; set; }
    public bool? LibraryRestrictionsEnabled { get; set; }
    public List<string>? AllowedLibraryIds { get; set; }
    public string? QualityPreference { get; set; }
    public string? Language { get; set; }
    public string? SubtitleLanguage { get; set; }
    public string? SubtitleMode { get; set; }
    public bool? ShowForcedSubtitles { get; set; }
}

/// <summary>A library the account can give its profiles.</summary>
public sealed class UserLibrary
{
    public string? Id { get; set; }
    public string? Name { get; set; }
    public string? Type { get; set; }
    public long? SortOrder { get; set; }
}
