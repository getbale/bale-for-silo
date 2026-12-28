using System.Globalization;
using System.Xml.Linq;
using Bale.Core.Playback;
using Bale.Core.Settings;
using Bale.Xbox.Services;
using static Bale.Core.Tests.FilmOpeningTestSupport;

namespace Bale.Core.Tests;

/// <summary>
/// The dav1d path applies grain on the GPU and has no setting (owner, 2026-11-27: GPU grain only). Debug grain
/// overrides are the only other requests.
/// </summary>
[Collection("Player seek")]
public sealed class Dav1dGpuGrainTests
{
    private static PlaybackRouteDecision Route(string? codec = "av1", bool software = true) =>
        new(true, software, codec, "aac", 0, 1920, 1080);

    private static Rav1gRouteDecision? Decision(bool rav1g) => rav1g
        ? new(true, 250, null, null, false, new(null, null, null, null, null)) : null;

    [Fact]
    public void NoGrainSettingIsLeftInTheAppOrItsPlumbing()
    {
        // The stored value is never read (Retired in native/bale-core/src/app_storage/names.rs), so no property or per-attempt
        // capture remains.
        Assert.Null(typeof(StoredSettings).GetProperty("Dav1dGpuFilmGrain"));
        Assert.DoesNotContain("GpuFilmGrain", Read("PlayerPage.cs.txt"));
        var media = Read("PlayerPage.Media.cs.txt");
        Assert.Equal("3", Option(Open(film: "av1 1080p", change: film => film with { Attempt = film.Attempt with { Av1Decoder = "dav1d" } }),
            "bale_film_grain_mode"));
        Assert.DoesNotContain("GpuFilmGrain", media);
    }

    private static void AssertNoZeroCopy(FFmpegInteropX.MediaSourceConfig config)
    {
        Assert.DoesNotContain("bale_zero_copy", config.FFmpegOptions.Keys);
        Assert.DoesNotContain("bale_d3d11_upload", config.FFmpegOptions.Keys);
    }

    private static string Read(string file) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, file));
}
