using Bale.Xbox.Services;
using Windows.UI.Xaml;

namespace Bale.Xbox;

public sealed partial class SettingsPage
{
    /// <summary>Accent: Rust's swatch chooser takes the list's place; a choice comes back as an event (OnRustEvent).</summary>
    private void ShowAccentV2() => OpenRustAccent();

    private void SaveAccentV2(string? value)
    {
        try
        {
            ProfileAccent.Save(value);
            SettingsError.Visibility = Visibility.Collapsed;
        }
        catch (Exception error)
        {
            Log.Error("Save Settings accent", error);
            SettingsError.Text = SettingsTextV2.AccentSaveError;
            SettingsError.Visibility = Visibility.Visible;
        }
        RefreshRowsV2();
    }
}
