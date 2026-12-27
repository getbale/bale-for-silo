namespace Bale.Core.Tests;

/// <summary>What the pages before a profile is open share in the app. The app builds only for Windows, so its sources are read.</summary>
public class ConnectionChromeTests
{
    [Fact]
    public void ConsentAndRemovalUseSharedSkylineModalDialog()
    {
        // HTTP consent and every question of a Rust page (Accounts' confirmations) use the shared modal, drawn by Rust.
        Assert.Contains("private SkylineModalDialog? _consent;", Source("RustAppPage.SignIn.cs"));
        Assert.Contains("private SkylineModalDialog? _question;", Source("RustAppPage.xaml.cs"));
        var shared = Source(Path.Combine("Controls", "SkylineModalDialog.cs"));
        Assert.Contains("_layer = new Grid { Visibility = Visibility.Collapsed };", shared);
        Assert.Contains("RustDialog.Open(", shared);
    }

    private static string Source(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", file));
}
