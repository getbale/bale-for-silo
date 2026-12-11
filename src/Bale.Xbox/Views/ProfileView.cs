using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Layout;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;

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
        Avatar = avatarUrl is null ? null : AvatarImage(avatarUrl, (int)ProfilesLayout.Xbox.PictureSize);
        // MarqueeProfileAvatar.kt: the ID-selected tint has a radial highlight/shade, not a flat fill.
        // Pre-rendered by scripts/generate-profile-art.py: UWP XAML has no RadialGradientBrush.
        AvatarFill = new ImageBrush
        {
            ImageSource = new BitmapImage(new Uri($"ms-appx:///Assets/ProfileAvatar-{ProfileTilePalette.Tint(profile.Id ?? string.Empty):X8}.png")),
            Stretch = Stretch.UniformToFill,
        };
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

    public ImageSource? Avatar { get; }

    public ImageBrush AvatarFill { get; }

    /// <summary>An image source for a profile picture: SVG through SvgImageSource, anything else decoded at the drawn size.</summary>
    public static ImageSource AvatarImage(Uri url, int size) =>
        ProfileAvatars.IsSvg(url)
            ? new SvgImageSource(url) { RasterizePixelWidth = size * 2, RasterizePixelHeight = size * 2 }
            : Services.Artwork.Load(url, width: size);
}
