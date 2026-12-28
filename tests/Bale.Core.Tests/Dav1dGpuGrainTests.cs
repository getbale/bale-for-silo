using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>
/// The dav1d path applies grain on the GPU and has no setting (owner, 2026-11-27: GPU grain only). Debug grain
/// overrides are the only other requests.
/// </summary>
[Collection("Player seek")]
public sealed class Dav1dGpuGrainTests
{
    [Fact]
    public void NoGrainSettingIsLeftInTheApp()
    {
        // The stored value is never read (Retired in native/bale-core/src/app_storage/names.rs), so no property remains.
        Assert.Null(typeof(StoredSettings).GetProperty("Dav1dGpuFilmGrain"));
    }
}
