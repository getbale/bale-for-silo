using Bale.Core.Native;
using Windows.System.Profile;

namespace Bale.Xbox.Services;

/// <summary>What the app is running on.</summary>
internal static class DeviceIdentity
{
    private static readonly Lazy<bool> SoftwareVideo = new(() => ConsoleFacts.Read("software_video", ConsoleAnswer.YesOrNo));

    public static bool IsXbox => AnalyticsInfo.VersionInfo.DeviceFamily == "Windows.Xbox";

    /// <summary>Whether this console may claim bundled AV1/MPEG-4 software video; decided once per launch.</summary>
    public static bool SoftwareVideoSupported => SoftwareVideo.Value;
}
