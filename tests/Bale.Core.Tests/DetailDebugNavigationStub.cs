using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;

// Run the real RustDetailPage.DebugNavigation.cs orchestration on Linux. Only the page state, the Rust visual and the
// player navigation are stand-ins; inventory reads use the real authenticated client.
namespace Bale.Xbox
{
    internal sealed class RustDetailEntry(string contentId)
    {
        public string ContentId { get; } = contentId;
        public string? EpisodeId { get; set; }
        public (string Kind, int Column)? Card { get; set; }
        public int Action { get; set; } = -1;
    }

    public sealed partial class RustDetailPage
    {
        private RustUi? _rust = new();
        private ItemDetail? _detail;
        private ItemDetail? _playDetail;
        private string? _playDetailFor;
        private string? _targetId;
        private int _trackChoiceRevision;
        private readonly bool _playDetailLoading = false;
        private readonly object _audioCapabilities = new();
        private readonly PlaybackSelectionState _selections = new();
        private IReadOnlyList<RustDetailAction> _actions = [new("play", "Play"), new("more", "More")];
        private readonly RustDetailEntry _entry = new("movie-1");
        internal string LoadState { get; private set; } = "loaded";
        internal bool SeasonsRead { get; } = true;
        private string? PlayTarget => _targetId;
        private ItemDetail? PlaybackDetail => _detail?.PlaysEpisodes == true ? _playDetail : _detail;

        internal RustDetailPage(ItemDetail owner, ItemDetail? episode = null)
        {
            _detail = owner;
            _playDetail = episode;
            _targetId = episode?.ContentId ?? owner.PlayTargetId;
        }

        internal ItemDetail Inventory => PlaybackDetail!;
        internal PlaybackSelection Selection => _selections.For(PlaybackDetail);
        internal ItemDetail Owner => _detail!;
        internal PlaybackSelectionState Selections => _selections;
        internal (ItemDetail Detail, PlaybackSelection Selection, double? Start, bool Exact)? Handoff { get; private set; }
        internal bool HasPlay { set => _actions = value ? [new("play", "Play")] : [new("coming-soon", "Soon")]; }
        internal int FocusedAction => _rust?.Focused ?? -1;
        internal int Summaries { get; private set; }
        internal string? PlayDetailFor => _playDetailFor;
        internal void Leave() => _rust = null;
        internal void ChangeTarget(string target) => _targetId = target;
        internal void ReloadPlayback() => LoadState = "loading";
        internal void ChangeTracks() => _trackChoiceRevision++;
        internal void ChangeFlags() => _detail = _detail! with { Flags = new(true, true, true) };

        private void Show(RustUi rust)
        {
            _ = _selections.For(PlaybackDetail);
            Summaries++;
        }

        private Task OpenPlayerAsync(ItemDetail detail, SiloClient client, double? start, bool exactStart = false)
        {
            Handoff = (PlaybackDetail!, Selection, start, exactStart);
            return Task.CompletedTask;
        }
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
