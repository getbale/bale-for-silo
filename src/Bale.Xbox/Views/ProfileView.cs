using Bale.Core.Api.Models;

namespace Bale.Xbox.Views;

public sealed class ProfileView
{
    public ProfileView(Profile profile, Uri? avatarUrl, bool managing = false, bool isAdd = false)
    {
        Profile = profile;
        IsManaging = managing;
        IsAdd = isAdd;
        AvatarUrl = avatarUrl;
        Initial = string.IsNullOrEmpty(profile.Name) ? "?" : profile.Name!.Substring(0, 1).ToUpperInvariant();
    }

    public Profile Profile { get; }

    public Uri? AvatarUrl { get; }

    public bool IsManaging { get; }
    public bool IsAdd { get; }
    public string Name => IsAdd ? "Add profile" : Profile.Name ?? string.Empty;
    public bool IsLocked => Profile.HasPin == true;
    public string AccessibleName => IsAdd ? Name : string.Join(", ", new[] { Name,
        Profile.HasPin == true ? "PIN protected" : null, Profile.IsChild == true ? "Kids profile" : null,
        IsManaging ? "Edit" : null }.Where(value => value is not null));

    public string Initial { get; }
}
