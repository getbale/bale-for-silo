using System.Buffers;
using System.Text;
using System.Text.Json;

namespace Bale.Core.Profiles;

/// <summary>What Bale sets of a profile. The request leaves out what is null.</summary>
public abstract class ProfileFields
{
    public string? Name { get; set; }
    public string? Avatar { get; set; }
    public string? Pin { get; set; }
    public bool? IsChild { get; set; }
    public string? MaxContentRating { get; set; }
    public bool? LibraryRestrictionsEnabled { get; set; }
    public List<string>? AllowedLibraryIds { get; set; }
    public string? QualityPreference { get; set; }
    public string? SubtitleMode { get; set; }

    /// <summary>The request's body, PIN included: never log it.</summary>
    internal string ToJson()
    {
        var body = new ArrayBufferWriter<byte>();
        using (var json = new Utf8JsonWriter(body))
        {
            json.WriteStartObject();
            Write(json);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(body.WrittenSpan);
    }

    private protected virtual void Write(Utf8JsonWriter json)
    {
        if (AllowedLibraryIds is not null)
        {
            json.WriteStartArray("allowed_library_ids");
            foreach (var id in AllowedLibraryIds) json.WriteStringValue(id);
            json.WriteEndArray();
        }
        if (Avatar is not null) json.WriteString("avatar", Avatar);
        if (IsChild is { } child) json.WriteBoolean("is_child", child);
        if (LibraryRestrictionsEnabled is { } restricted) json.WriteBoolean("library_restrictions_enabled", restricted);
        if (MaxContentRating is not null) json.WriteString("max_content_rating", MaxContentRating);
        if (Name is not null) json.WriteString("name", Name);
        if (Pin is not null) json.WriteString("pin", Pin);
        if (QualityPreference is not null) json.WriteString("quality_preference", QualityPreference);
        if (SubtitleMode is not null) json.WriteString("subtitle_mode", SubtitleMode);
    }
}

/// <summary>A new profile.</summary>
public sealed class ProfileCreate : ProfileFields;

/// <summary>A profile's change. ProfileApi.kt toProfileUpdate: leaving a field out keeps it, an explicit null removes it.</summary>
public sealed class ProfilePatch : ProfileFields
{
    public bool ClearPin { get; init; }
    public bool ClearRating { get; init; }

    private protected override void Write(Utf8JsonWriter json)
    {
        base.Write(json);
        if (ClearPin) json.WriteNull("pin");
        if (ClearRating) json.WriteNull("max_content_rating");
    }
}
