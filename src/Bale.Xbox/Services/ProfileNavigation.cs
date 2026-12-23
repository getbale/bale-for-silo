using Bale.Core.Auth;
using Bale.Core.Profiles;

namespace Bale.Xbox.Services;

/// <summary>Carry the same household gate through picker/create/edit without changing the viewer.</summary>
/// <remarks>StartAdd opens the new-profile form (after the primary's PIN) once the picker loads: the profile menu's Add Profile.
/// StartPin (previews only) opens the first locked profile's PIN pad. Opened is the profile a switch has just closed: focus
/// starts on it.</remarks>
internal sealed record ProfileNavigation(IProfileRepository Repository, Func<string?, Uri?> ResolveAvatar, bool IsPreview = false,
    bool StartAdd = false, bool StartPin = false, string? Opened = null)
{
    /// <summary>The picture the form has now: the profile's own, or the preset chosen in the form.</summary>
    internal Uri? PictureUrl(ProfileForm form) => ProfileAvatars.ImageUrl(form.PreviewAvatarUrl, ResolveAvatar)
        ?? ProfileAvatarPresets.Parse(form.EffectiveAvatar)?.ImageUrl;
}

internal sealed record ProfileEditorNavigation(ProfileNavigation Household, Profile? Profile = null)
{
    /// <summary>The half-filled form while its picture is being chosen. Back navigation restores the same parameter.</summary>
    internal ProfileForm? Draft { get; set; }
}

internal sealed record ProfilePictureNavigation(ProfileNavigation Household, ProfileForm Form);
