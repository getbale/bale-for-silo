namespace Bale.Core.Auth;

/// <summary>What the sign-in QR code encodes; AboutLinks.QrSvg draws it.</summary>
public static class DeviceLoginQrCode
{
    /// <summary>
    /// The official TvLoginViewModel.kt encodes verificationUriComplete, including the user code,
    /// not the display-only /activate address. The base URI is a fallback for older servers.
    /// </summary>
    public static string Content(DeviceLoginTicket ticket) =>
        string.IsNullOrWhiteSpace(ticket.VerificationUriComplete) ? ticket.VerificationUri : ticket.VerificationUriComplete;
}
