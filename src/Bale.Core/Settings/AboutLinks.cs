using QRCoder;

namespace Bale.Core.Settings;

/// <summary>
/// Settings › Server › About's links, shown as text and as a QR code for a phone, since the console has no reader for
/// them: the privacy policy (TvSettingsScreen.kt TvServerSettingsPane, TvPrivacyPolicyDialog) and the source code with
/// its licences, which the AGPL and the bundled components' licences ask Bale to point to (Bale only).
/// </summary>
public static class AboutLinks
{
    public const string PrivacyPolicyUrl = "https://github.com/getbale/bale-for-silo/blob/main/PRIVACY.md";
    public const string SourceUrl = "https://github.com/getbale/bale-for-silo";

    /// <summary>The link as a QR code in SVG: one square per dark module (quiet zone included) on a clear field, for a
    /// renderer that draws vector art (the Rust dialog).</summary>
    public static string QrSvg(string url)
    {
        using var data = QRCodeGenerator.GenerateQrCode(url, QRCodeGenerator.ECCLevel.M);
        var matrix = data.ModuleMatrix;
        var size = matrix.Count;
        var path = new System.Text.StringBuilder();
        for (var y = 0; y < size; y++)
            for (var x = 0; x < size; x++)
                if (matrix[y][x]) path.Append('M').Append(x).Append(' ').Append(y).Append("h1v1h-1z");
        return $"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><path fill=\"#000000\" d=\"{path}\"/></svg>";
    }
}
