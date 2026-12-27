using Bale.Core.Profiles;

namespace Bale.Xbox.Views;

/// <summary>The profile whose PIN is asked for.</summary>
public sealed class ProfileView
{
    public ProfileView(Profile profile, Uri? avatarUrl)
    {
        Profile = profile;
        AvatarUrl = avatarUrl;
        Initial = string.IsNullOrEmpty(profile.Name) ? "?" : profile.Name!.Substring(0, 1).ToUpperInvariant();
    }

    public Profile Profile { get; }

    public Uri? AvatarUrl { get; }

    public string Name => Profile.Name ?? string.Empty;

    public string Initial { get; }
}
