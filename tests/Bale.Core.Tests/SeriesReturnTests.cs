using Bale.Core.Playback;
using Bale.Xbox.Services;

namespace Bale.Core.Tests;

[Collection("What the player left")]
public class SeriesReturnTests
{
    [Fact]
    public void TheSeriesReturnIsTakenOnce()
    {
        var played = new SeriesPlaybackReturn("show", "e1-2", 1);
        SeriesReturn.Record(played);
        // The next title's page takes it, whichever that is (RustTitleEntryTests), and leaves one of another series aside
        // (native/bale-app/src/title_page/tests/returns.rs).
        Assert.Equal(played, SeriesReturn.Take());
        Assert.Null(SeriesReturn.Take());
    }
}
