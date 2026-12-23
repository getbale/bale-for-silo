using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Tests;
using Bale.Xbox.Services;

// Run the real RustDetailPage.DebugNavigation.cs orchestration on Linux, with a real entry and its title's page. Only what is
// drawn, bale_ui's focus and the player navigation are stand-ins; inventory reads use the real authenticated client.
namespace Bale.Xbox
{
    public sealed partial class RustDetailPage : IDisposable
    {
        private readonly RustUi? _rust = new();
        private readonly RustDetailEntry _entry;
        private TitlePage? _page;

        internal RustDetailPage(SiloClient client, string id, string kind)
        {
            // It is known what Auto goes by, whatever that is.
            _entry = new(id, kind) { Auto = new(null, null, new([])) };
            _page = Page = _entry.Show(client, View);
        }

        /// <summary>The title's page, which stays when the viewer leaves.</summary>
        internal TitlePage Page { get; }
        internal TitlePageTests.View View { get; } = new();
        internal PlaybackSelectionState Picks => _entry.Picks;
        internal ItemDetail Inventory => Page.Line()!.Playable!;
        internal PlaybackSelection Selection => Picks.For(Inventory);
        internal (ItemDetail Detail, PlaybackSelection Selection, double? Start, bool Exact)? Handoff { get; private set; }
        internal int FocusedAction => _rust!.Focused;

        internal void Leave()
        {
            Page.Detach();
            _page = null;
        }

        internal void PickATrack() => _entry.TrackPicks++;

        private async Task PlayAsync(TitlePage page, string id, long? numberEnd, double? start, bool exactStart) =>
            Handoff = (await page.ReadToPlayAsync(id), Selection, start, exactStart);

        public void Dispose() => _entry.Dispose();
    }
}

namespace Bale.Xbox.Services
{
    internal static class Session
    {
        // Only DebugNavigationFileTests uses this stand-in; xUnit serializes cases in that class.
        internal static SiloClient? Client { get; set; }
    }

    internal sealed class RustUi
    {
        internal int Focused { get; private set; } = -1;
        internal void FocusAction(int index) => Focused = index;
    }
}
