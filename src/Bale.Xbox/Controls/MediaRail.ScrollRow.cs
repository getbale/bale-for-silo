#if DEBUG_SERVER
using Bale.Core.Browse;

namespace Bale.Xbox.Controls;

public sealed partial class MediaRail
{
    /// <summary>The token-based slots for rails measured by bale-debug.sh scroll-row.</summary>
    internal RailSlotLayout? DebugLayoutV2Slots => _v2Slots;
}
#endif
