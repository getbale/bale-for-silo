using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox.Views;

/// <summary>A round profile picture. Its tint and the name's initial show until the image is in.</summary>
internal sealed class ProfilePicture
{
    private readonly Ellipse _fill = new();
    private readonly ImageBrush _image = new() { Stretch = Stretch.UniformToFill };
    private readonly TextBlock _initial;

    internal Grid Root { get; }

    internal ProfilePicture(double size)
    {
        _initial = new TextBlock
        {
            FontFamily = LayoutV2.Inter,
            FontSize = size / 3,
            FontWeight = FontWeights.Bold,
            Foreground = LayoutV2.White,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        Root = new Grid { Width = size, Height = size };
        Root.Children.Add(_fill);
        Root.Children.Add(_initial);
        Root.Children.Add(new Ellipse { Fill = _image });
    }

    internal static Grid Of(ProfileView profile, double size)
    {
        var picture = new ProfilePicture(size);
        picture.Show(profile);
        return picture.Root;
    }

    internal void Show(ProfileView profile) => Show(profile.AvatarFill, profile.Initial, profile.Avatar);

    internal void Show(Brush fill, string initial, ImageSource? image)
    {
        _fill.Fill = fill;
        _initial.Text = initial;
        _image.ImageSource = image;
    }
}
