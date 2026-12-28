using Windows.System.Profile;

namespace Bale.Xbox.Services;

/// <summary>What the app is running on.</summary>
internal static class DeviceIdentity
{
    public static bool IsXbox => AnalyticsInfo.VersionInfo.DeviceFamily == "Windows.Xbox";
}
