using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class ProfileEditorPage
{
    private void ShowLoadingFields(bool loading)
    {
        EditorLayout.Opacity = loading ? 0 : 1;
        EditorLayout.IsHitTestVisible = !loading;
        FormScroller.IsEnabled = !loading;
        LoadingTiles.Visibility = loading ? Visibility.Visible : Visibility.Collapsed;
        if (loading)
        {
            LayoutUpdated += DrawLoadingFields;
            DrawLoadingFields(this, null);
        }
        else
        {
            LayoutUpdated -= DrawLoadingFields;
            LoadingTiles.Children.Clear();
        }
    }

    private void DrawLoadingFields(object? sender, object? args)
    {
        if (NameField.ActualWidth <= 0 || PreviewArt.ActualWidth <= 0 || Styles.ActualHeight <= 0) return;
        // Use the measured form and its existing control styles, including the avatar mode's actual footprint.
        LayoutUpdated -= DrawLoadingFields;
        DrawField(PreviewArt, PreviewArt.CornerRadius.TopLeft);
        if (Styles.ItemsPanelRoot is Panel styles)
            foreach (var child in styles.Children.OfType<FrameworkElement>())
                DrawField(child, Math.Min(child.ActualHeight, child.ActualWidth) / 2);
        if (Avatars.Visibility == Visibility.Visible && Avatars.ItemsPanelRoot is Panel avatars)
            foreach (var child in avatars.Children.OfType<FrameworkElement>())
                DrawField(child, Math.Min(child.ActualHeight, child.ActualWidth) / 2);
        if (InitialsHint.Visibility == Visibility.Visible) DrawField(InitialsHint, InitialsHint.CornerRadius.TopLeft);
        DrawField(NameField, NameField.CornerRadius.TopLeft);
        DrawField(PinField, PinField.CornerRadius.TopLeft);
        DrawField(ChildSwitch, ChildSwitch.CornerRadius.TopLeft);
    }

    private void DrawField(FrameworkElement element, double radius)
    {
        var origin = element.TransformToVisual(LoadingTiles).TransformPoint(default);
        LoadingSkeleton.Shape(LoadingTiles, origin.X, origin.Y, element.ActualWidth, element.ActualHeight, radius);
    }
}
