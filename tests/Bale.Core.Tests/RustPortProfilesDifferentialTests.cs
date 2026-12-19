using System.Globalization;
using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Native;
using Bale.Core.Profiles;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

/// <summary>
/// Differential tests comparing the Rust-backed slice 24 (profile form, access limits, avatar presets, device codes)
/// against the C# originals in <c>Reference/</c> (docs/rust-port.md).
/// </summary>
public class RustPortProfilesDifferentialTests
{
    private static readonly string[] Words =
    [
        "", " ", "\u3000", "Alice", " alice ", "ALICE\u00a0", "İ", "i", "ı", "I", "ſ", "s", "S", "ß", "SS", "ᾳ", "ᾼ", "Σ", "ς", "σ",
        "e\u0301", "é", "É", "😀", "𐐨", "𐐀", "\uffff", "a:b", "PG", "G", "R", "TV-Y7", "1", "2", "B", "b", "initials",
        "identicon", "fun-emoji", "pixel-art-neutral", "preset:dicebear:fun-emoji:a:b", " PRESET:DiceBear: identicon : x ",
        "preset:dicebear:initials:Al", "preset:dicebear::x", "preset:dicebear:a", "preſet:dicebear:a:b", "/stored.png",
        "4821-7730", "ab-cd ef gh", "１２３４５６７８", "😀1234567", "ǆ2345678", "https://a.b/x/", "HTTPS://a.b//", "httpſ://a.b", "http://a.b/",
        " https://a.b/x?code=1?2 ", "https://", "https:///", "?", "/",
    ];

    private static string Text(Random random)
    {
        if (random.Next(4) > 0) return Words[random.Next(Words.Length)];
        var text = new StringBuilder();
        for (var count = random.Next(1, 4); count > 0; count--) text.Append(Words[random.Next(Words.Length)]);
        return text.ToString();
    }

    private static string? Maybe(Random random) => random.Next(4) == 0 ? null : Text(random);

    private static string[] Ids(Random random)
    {
        string[] ids = ["1", "2", "10", "B", "b", "é", "😀", "\uffff", "", "İ"];
        return Enumerable.Range(0, random.Next(5)).Select(_ => ids[random.Next(ids.Length)]).ToArray();
    }

    private static HashSet<string>? Assignable(Random random) => random.Next(3) == 0 ? null : Ids(random).ToHashSet();

    private static void Same(ReferenceProfileAccessLimits expected, ProfileAccessLimits actual)
    {
        Assert.Equal((expected.IsChild, expected.MaxContentRating, expected.LibraryRestrictionsEnabled, expected.RatingTouched, expected.LibrariesTouched),
            (actual.IsChild, actual.MaxContentRating, actual.LibraryRestrictionsEnabled, actual.RatingTouched, actual.LibrariesTouched));
        Assert.Equal(expected.AllowedLibraryIds, actual.AllowedLibraryIds);
    }

    private static void Same(ReferenceProfileAvatarPresets.Preset? expected, ProfileAvatarPresets.Preset? actual)
    {
        Assert.Equal((expected?.StyleId, expected?.Seed, expected?.Reference), (actual?.StyleId, actual?.Seed, actual?.Reference));
    }

    private static Profile RandomProfile(Random random) => new()
    {
        Id = random.Next(5) == 0 ? null : random.Next(3).ToString(CultureInfo.InvariantCulture),
        Name = Maybe(random),
        Avatar = Maybe(random),
        AvatarUrl = Maybe(random),
        HasPin = random.Next(3) switch { 0 => null, 1 => false, _ => true },
        IsChild = random.Next(2) == 0,
        MaxContentRating = Maybe(random),
        LibraryRestrictionsEnabled = random.Next(2) == 0,
        AllowedLibraryIds = random.Next(4) == 0 ? null : random.Next(8) == 0 ? [null!, "1"] : [.. Ids(random)],
        QualityPreference = Maybe(random),
        SubtitleMode = Maybe(random),
    };

    [Fact]
    public void RandomEditsMatchReference()
    {
        var random = new Random(24);
        for (var round = 0; round < 3000; round++)
        {
            var profile = random.Next(3) == 0 ? null : RandomProfile(random);
            var expected = new ReferenceProfileForm(profile);
            var actual = new ProfileForm(profile);
            for (var step = random.Next(8); step > 0; step--) Change(random, expected, actual);

            Same(expected.Access, actual.Access);
            for (var read = 0; read < 2; read++) // The second read comes from the form's cache.
            {
                Assert.Equal(expected.EffectiveAvatar, actual.EffectiveAvatar);
                Assert.Equal(expected.PreviewAvatarUrl, actual.PreviewAvatarUrl);
            }
            Assert.Equal(expected.ActivePresetSeed, actual.ActivePresetSeed);
            Assert.Equal(expected.PinValue, actual.PinValue);

            var profiles = Enumerable.Range(0, random.Next(4)).Select(_ => RandomProfile(random)).ToArray();
            var assignable = Assignable(random);
            Assert.Equal(expected.Validate(profiles, assignable), actual.Validate(profiles, assignable));
            Same(expected.BuildCreate(), actual.BuildCreate());
            if (expected.IsEditing || profile is not null) Same(expected.BuildUpdate(assignable), actual.BuildUpdate(assignable));
            else Assert.Throws<InvalidOperationException>(() => actual.BuildUpdate(assignable));
        }
    }

    private static void Change(Random random, ReferenceProfileForm expected, ProfileForm actual)
    {
        var text = Text(random);
        var flag = random.Next(2) == 0;
        switch (random.Next(11))
        {
            case 0: expected.Name = actual.Name = text; break;
            case 1:
                var style = Maybe(random) ?? "identicon";
                expected.SelectStyle(style);
                actual.SelectStyle(style);
                break;
            case 2:
                var batch = random.Next(4);
                var at = random.Next(18);
                expected.SelectAvatar(ReferenceProfileAvatarPresets.Batch(expected.AvatarStyleId, batch)[at], batch);
                actual.SelectAvatar(ProfileAvatarPresets.Batch(actual.AvatarStyleId, batch)[at], batch);
                break;
            case 3: expected.Shuffle(); actual.Shuffle(); break;
            case 4: expected.TogglePin(flag); actual.TogglePin(flag); break;
            case 5:
                string[] pins = ["", "1", "1234", "12345", "a1b2", "１２３４"];
                var pin = pins[random.Next(pins.Length)];
                expected.ConfirmPin(pin);
                actual.ConfirmPin(pin);
                break;
            case 6: expected.Access = expected.Access.WithChild(flag); actual.Access = actual.Access.WithChild(flag); break;
            case 7:
                var rating = Maybe(random);
                expected.Access = expected.Access.WithRating(rating);
                actual.Access = actual.Access.WithRating(rating);
                break;
            case 8: expected.Access = expected.Access.WithRestrictions(flag); actual.Access = actual.Access.WithRestrictions(flag); break;
            default:
                foreach (var id in Ids(random))
                {
                    expected.Access = expected.Access.WithLibrary(id, flag);
                    actual.Access = actual.Access.WithLibrary(id, flag);
                }
                break;
        }
    }

    private static void Same(ProfileCreate expected, ProfileCreate actual)
    {
        Assert.Equal((expected.Name, expected.Avatar, expected.Pin, expected.IsChild, expected.MaxContentRating, expected.LibraryRestrictionsEnabled, expected.SubtitleMode),
            (actual.Name, actual.Avatar, actual.Pin, actual.IsChild, actual.MaxContentRating, actual.LibraryRestrictionsEnabled, actual.SubtitleMode));
        Assert.Equal(expected.AllowedLibraryIds, actual.AllowedLibraryIds);
    }

    private static void Same(ProfilePatch expected, ProfilePatch actual)
    {
        Assert.Equal((expected.Name, expected.Avatar, expected.Pin, expected.ClearPin, expected.IsChild, expected.MaxContentRating, expected.ClearRating),
            (actual.Name, actual.Avatar, actual.Pin, actual.ClearPin, actual.IsChild, actual.MaxContentRating, actual.ClearRating));
        Assert.Equal((expected.LibraryRestrictionsEnabled, expected.QualityPreference, expected.SubtitleMode),
            (actual.LibraryRestrictionsEnabled, actual.QualityPreference, actual.SubtitleMode));
        Assert.Equal(expected.AllowedLibraryIds, actual.AllowedLibraryIds);
    }

    [Fact]
    public void AccessLimitsMatchReference()
    {
        var random = new Random(2424);
        Assert.Equal(ReferenceProfileAccessLimits.Ratings, ProfileAccessLimits.Ratings);
        for (var round = 0; round < 3000; round++)
        {
            var (first, second) = (RandomProfile(random), RandomProfile(random));
            var (expected, loaded) = (ReferenceProfileAccessLimits.From(first), ReferenceProfileAccessLimits.From(second));
            var (actual, actualLoaded) = (ProfileAccessLimits.From(first), ProfileAccessLimits.From(second));
            var assignable = Assignable(random);
            Assert.Equal(expected.AllowlistChangedFrom(loaded), actual.AllowlistChangedFrom(actualLoaded));
            Assert.Equal(expected.NeedsLibrary(loaded, assignable), actual.NeedsLibrary(actualLoaded, assignable));
            Assert.Equal(expected.NeedsLibrary(null, assignable), actual.NeedsLibrary(null, assignable));
            var rating = Maybe(random);
            Assert.Equal(ReferenceProfileAccessLimits.RatingOptions(rating), ProfileAccessLimits.RatingOptions(rating));
            Assert.Equal(ReferenceProfileAccessLimits.RatingCaption(rating), ProfileAccessLimits.RatingCaption(rating));
        }
    }

    [Fact]
    public void AvatarPresetsMatchReference()
    {
        var random = new Random(242424);
        Assert.Equal(ReferenceProfileAvatarPresets.DefaultStyleId, ProfileAvatarPresets.DefaultStyleId);
        Assert.Equal(ReferenceProfileAvatarPresets.Styles.Select(style => (style.Id, style.Label, style.Summary)),
            ProfileAvatarPresets.Styles.Select(style => (style.Id, style.Label, style.Summary)));
        Same(ReferenceProfileAvatarPresets.Parse(null), ProfileAvatarPresets.Parse(null));
        for (var round = 0; round < 3000; round++)
        {
            var style = random.Next(2) == 0 ? ProfileAvatarPresets.Styles[random.Next(5)].Id : Text(random);
            var batch = random.Next(3) switch { 0 => random.Next(-40, 40), 1 => int.MaxValue - random.Next(3), _ => random.Next(int.MinValue, int.MaxValue) };
            Assert.Equal(ReferenceProfileAvatarPresets.Batch(style, batch).Select(preset => preset.Reference),
                ProfileAvatarPresets.Batch(style, batch).Select(preset => preset.Reference));
            var (name, seed, avatar) = (Text(random), Maybe(random), Maybe(random));
            Same(ReferenceProfileAvatarPresets.Parse(name), ProfileAvatarPresets.Parse(name));
            Assert.Equal(ReferenceProfileAvatarPresets.EffectiveReference(style, seed, batch, name, avatar),
                ProfileAvatarPresets.EffectiveReference(style, seed, batch, name, avatar));
            Assert.Equal(ReferenceProfileAvatarPresets.PreviewTint(name, style), ProfileAvatarPresets.PreviewTint(name, style));
        }
    }

    [Fact]
    public void DeviceCodesMatchReference()
    {
        var random = new Random(24242424);
        for (var round = 0; round < 5000; round++)
        {
            var (text, uri) = (Text(random), Maybe(random));
            Assert.Equal(ReferenceDeviceCodeFormat.Normalize(text), DeviceCodeFormat.Normalize(text));
            Assert.Equal(ReferenceDeviceCodeFormat.Display(text), DeviceCodeFormat.Display(text));
            Assert.Equal(ReferenceDeviceCodeFormat.ActivateText(uri, text), DeviceCodeFormat.ActivateText(uri, text));
        }
    }

    /// <summary>
    /// A character whose casing the runtime takes from an ICU newer than its own character data: which answer it
    /// gives then depends on the machine, so it is no reference.
    /// </summary>
    private static bool NewerThanDotNet(string cased) =>
        CharUnicodeInfo.GetUnicodeCategory(cased, 0) == UnicodeCategory.OtherNotAssigned;

    [Fact]
    public void NormalizeMatchesDotNetOverTheWholeBmp()
    {
        var text = new string(Enumerable.Range(0, 0x10000).Select(unit => (char)unit)
            .Where(unit => !char.IsSurrogate(unit) && !NewerThanDotNet(char.ToUpperInvariant(unit).ToString())).ToArray());
        Assert.Equal(ReferenceDeviceCodeFormat.Normalize(text), DeviceCodeFormat.Normalize(text));
        Assert.Equal(ReferenceDeviceCodeFormat.Normalize("a😀b𐐨c"), DeviceCodeFormat.Normalize("a😀b𐐨c"));
    }

    [Fact]
    public void DuplicateNamesCompareLikeOrdinalIgnoreCaseOverUnicode()
    {
        // The distances between the cases of the paired scripts outside the BMP.
        int[] distances = [1, 0x1b, 0x20, 0x22, 0x27, 0x28, 0x40];
        for (var code = 0; code < 0x20000; code++)
        {
            if (code is >= 0xD800 and <= 0xDFFF) continue;
            var name = char.ConvertFromUtf32(code);
            if (string.IsNullOrWhiteSpace(name)) continue;
            var others = new List<string> { name.ToUpperInvariant(), name.ToLowerInvariant() };
            if (code >= 0x10000) others.AddRange(distances.Select(distance => char.ConvertFromUtf32(code + distance)));
            others.RemoveAll(other => other == name || NewerThanDotNet(other));
            if (others.Count == 0) continue;
            var expected = others.Any(other => string.Equals(other, name, StringComparison.OrdinalIgnoreCase));
            var taken = BaleCoreProfiles.Validate(null, name, others.Select(other => new Profile { Id = "1", Name = other }).ToArray(),
                false, 0, new(), null, null) is not null;
            Assert.True(expected == taken, $"U+{code:X4}: .NET {expected}, Rust {taken}");
        }
    }
}
