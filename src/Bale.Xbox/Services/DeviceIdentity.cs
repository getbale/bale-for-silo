using Bale.Core.Connection;
using Bale.Core.Native;
using Windows.System.Profile;

namespace Bale.Xbox.Services;

/// <summary>Who this install is to a server (native/bale-native/src/console/identity.rs).</summary>
internal static class DeviceIdentity
{
    private static readonly Lazy<bool> SoftwareVideo = new(() => ConsoleFacts.Read("software_video", ConsoleAnswer.YesOrNo));

    public static bool IsXbox => AnalyticsInfo.VersionInfo.DeviceFamily == "Windows.Xbox";

    /// <summary>Whether this console may claim bundled AV1/MPEG-4 software video; decided once per launch.</summary>
    public static bool SoftwareVideoSupported => SoftwareVideo.Value;

    public static ClientIdentity Current() => ConsoleFacts.Read("identity", ConsoleAnswer.Identity)!;
}
