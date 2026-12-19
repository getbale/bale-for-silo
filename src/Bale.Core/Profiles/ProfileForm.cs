using Bale.Core.Api.Models;
using Bale.Core.Native;
using Microsoft.Kiota.Abstractions.Serialization;

namespace Bale.Core.Profiles;

/// <summary>
/// TvCreateProfileViewModel.kt / TvEditProfileViewModel.kt, independent of XAML and transport. The state and the
/// requests; the rules are in native/bale-core/src/profile_form.rs.
/// </summary>
public sealed class ProfileForm
{
    private readonly ProfileAccessLimits? _loadedAccess;
    private readonly bool _loadedHasPin;
    private ((string, string?, int, string, string?) Inputs, string Reference)? _effectiveAvatar;

    public ProfileForm(Profile? profile = null)
    {
        ProfileId = profile?.Id;
        Name = profile?.Name ?? string.Empty;
        SelectedAvatar = profile?.Avatar;
        SelectedAvatarUrl = profile?.AvatarUrl;
        var preset = ProfileAvatarPresets.Parse(SelectedAvatar);
        AvatarStyleId = preset?.StyleId ?? ProfileAvatarPresets.DefaultStyleId;
        SelectedAvatarSeed = preset?.Seed;
        _loadedAccess = profile is null ? null : ProfileAccessLimits.From(profile);
        Access = _loadedAccess ?? new();
        PinEnabled = _loadedHasPin = profile?.HasPin == true;
        QualityPreference = profile?.QualityPreference;
        SubtitleMode = profile?.SubtitleMode;
    }

    public string? ProfileId { get; }
    public bool IsEditing => ProfileId is not null;
    public string Name { get; set; }
    public string? SelectedAvatar { get; private set; }
    public string? SelectedAvatarUrl { get; private set; }
    public string AvatarStyleId { get; private set; }
    public string? SelectedAvatarSeed { get; private set; }
    public int AvatarBatch { get; private set; }
    public ProfileAccessLimits Access { get; set; }
    public bool PinEnabled { get; private set; }
    public string Pin { get; private set; } = string.Empty;
    public string? QualityPreference { get; private set; }
    public string? SubtitleMode { get; private set; }

    /// <summary>Pages read it on every update, so it is worked out again only after one of its inputs changed.</summary>
    public string EffectiveAvatar
    {
        get
        {
            var inputs = (AvatarStyleId, SelectedAvatarSeed, AvatarBatch, Name, SelectedAvatar);
            if (_effectiveAvatar is { } known && known.Inputs == inputs) return known.Reference;
            var reference = ProfileAvatarPresets.EffectiveReference(AvatarStyleId, SelectedAvatarSeed, AvatarBatch, Name, SelectedAvatar);
            _effectiveAvatar = (inputs, reference);
            return reference;
        }
    }

    public string? PreviewAvatarUrl => EffectiveAvatar == SelectedAvatar ? SelectedAvatarUrl : null;
    public string ActivePresetSeed => SelectedAvatarSeed ?? ProfileAvatarPresets.Parse(SelectedAvatar)?.Seed ?? ProfileAvatarPresets.Batch(AvatarStyleId, AvatarBatch)[0].Seed;

    public void SelectStyle(string styleId)
    {
        AvatarStyleId = styleId;
        AvatarBatch = 0;
        ClearAvatar();
    }

    /// <param name="batch">The batch the picture came from, so the picker opens on it again.</param>
    public void SelectAvatar(ProfileAvatarPresets.Preset preset, int batch = 0)
    {
        AvatarBatch = batch;
        AvatarStyleId = preset.StyleId;
        SelectedAvatar = preset.Reference;
        SelectedAvatarSeed = preset.Seed;
        SelectedAvatarUrl = null;
    }

    public void Shuffle()
    {
        AvatarBatch++;
        ClearAvatar();
    }

    private void ClearAvatar() => (SelectedAvatar, SelectedAvatarUrl, SelectedAvatarSeed) = (null, null, null);
    public void TogglePin(bool enabled)
    {
        PinEnabled = enabled;
        if (!enabled) Pin = string.Empty;
    }

    // TvProfileForm.kt: a blank confirmation keeps the enabled flag; Remove is the deliberate clear.
    public void ConfirmPin(string value)
    {
        Pin = new string(value.Where(char.IsDigit).Take(4).ToArray());
        if (Pin.Length > 0) PinEnabled = true;
    }

    public void SelectQuality(string value) => QualityPreference = value.Trim().ToLowerInvariant() switch
    {
        "" or "auto" or "original" or "source" or "max" => null,
        "4k" or "2160p" => "2160p",
        var quality => quality,
    };
    public void SelectSubtitleMode(string value) => SubtitleMode = value.ToLowerInvariant().Replace(' ', '_');

    public string? Validate(IReadOnlyList<Profile> profiles, IReadOnlySet<string>? assignable = null) =>
        BaleCoreProfiles.Validate(ProfileId, Name, profiles, PinEnabled, Pin.Length, Access, _loadedAccess, assignable);

    /// <summary>The v1-shaped VM value: new digits set, explicit empty removes, null keeps. ProfileApi.kt maps the clear to v2 null.</summary>
    public string? PinValue => BaleCoreProfiles.PinChange(PinEnabled, Pin.Length, _loadedHasPin) switch
    {
        "set" => Pin,
        "clear" => "",
        _ => null,
    };

    public ProfileCreate BuildCreate() => new()
    {
        Name = Name,
        Avatar = EffectiveAvatar,
        Pin = PinEnabled ? Pin : null,
        IsChild = Access.IsChild ? true : null,
        MaxContentRating = Access.MaxContentRating,
        LibraryRestrictionsEnabled = Access.LibraryRestrictionsEnabled ? true : null,
        AllowedLibraryIds = Access.LibraryRestrictionsEnabled ? Access.AllowedLibraryIds.Order(StringComparer.Ordinal).ToList() : null,
        SubtitleMode = SubtitleMode,
    };

    public ProfilePatch BuildUpdate(IReadOnlySet<string>? assignable = null)
    {
        var loaded = _loadedAccess ?? throw new InvalidOperationException("A new profile is not an edit.");
        var changes = BaleCoreProfiles.Update(Access, loaded, assignable);
        var pin = PinValue;
        return new()
        {
            Name = Name,
            Avatar = EffectiveAvatar,
            Pin = string.IsNullOrEmpty(pin) ? null : pin,
            ClearPin = pin == "",
            IsChild = Access.IsChild,
            MaxContentRating = changes.MaxContentRating,
            ClearRating = changes.ClearRating,
            LibraryRestrictionsEnabled = changes.LibraryRestrictionsEnabled,
            AllowedLibraryIds = changes.AllowedLibraryIds?.ToList(),
            QualityPreference = QualityPreference,
            SubtitleMode = SubtitleMode,
        };
    }
}

/// <summary>ProfileApi.kt toProfileUpdate: preserve omission versus an explicit v2 PATCH null without editing generated models.</summary>
public sealed class ProfilePatch : ProfileUpdate
{
    public bool ClearPin { get; init; }
    public bool ClearRating { get; init; }
    public override void Serialize(ISerializationWriter writer)
    {
        base.Serialize(writer);
        if (ClearPin) writer.WriteNullValue("pin");
        if (ClearRating) writer.WriteNullValue("max_content_rating");
    }
}
