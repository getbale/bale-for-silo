using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

/// <summary>Which track Auto takes with them is tested in native/bale-core/src/title_choice/auto_audio/tests.rs.</summary>
public class XboxAudioCapabilitiesTests
{
    [Fact]
    public void DetailAndPlanningShareDecodeCapabilitiesButClaimNoPassthrough()
    {
        Assert.Same(ConsoleEvidence.Default.AudioDecodeCodecs, XboxAudioCapabilities.Current.DecodeCodecs);
        Assert.Null(XboxAudioCapabilities.Current.Passthrough);
    }
}
