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
            _entry = new(id, kind);
            _page = Page = _entry.Show(client, View);
            // It is known what Auto goes by, whatever that is.
            Page.GoBy(new(null, null, new([])));
        }

        /// <summary>The title's page, which stays when the viewer leaves.</summary>
        internal TitlePage Page { get; }
        internal TitlePageTests.View View { get; } = new();
        internal (TitlePageLaunch Launch, double? Start, bool Exact)? Handoff { get; private set; }
        internal int FocusedAction => _rust!.Focused;

        /// <summary>What Play would start the player with.</summary>
        internal async Task<TitlePageLaunch> LaunchAsync() => (await Page.LaunchAsync(Page.Play()!.Id))!;

        internal void Leave()
        {
            Page.Detach();
            _page = null;
        }

        /// <summary>The viewer picks a track in "…".</summary>
        internal void PickATrack(PlaybackSelectorKind kind, int track)
        {
            _debugTrackPicks++;
            Page.Pick(kind, new("", "", false, TrackIndex: track));
        }

        private async Task PlayAsync(TitlePage page, string id, long? numberEnd, double? start, bool exactStart) =>
            Handoff = ((await page.LaunchAsync(id))!, start, exactStart);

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
