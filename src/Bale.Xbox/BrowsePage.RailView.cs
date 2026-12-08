using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>
/// Rows whose cards are a <see cref="RailView"/> on the Rust rail model (ui-spec §2.3 rule 7, docs/rust-port.md "Rail model
/// (phase 2)"). Their positions are the model's, so a return places a row's offset at once and binds its card before
/// focusing it: none of the ListView path's extent waits, slot holds, drift repairs or retries apply to them.
/// </summary>
public sealed partial class BrowsePage
{
    private MediaRail? TreeShelf(int index) =>
        Rows.ContainerFromIndex(index) is DependencyObject container ? FindChild<MediaRail>(container) : null;

    /// <summary>Row <paramref name="index"/>'s rail view, when that row has one (else it uses the ListView path).</summary>
    private RailView? TreeModelView(int index) => TreeShelf(index)?.ModelView;

    private void AttachModelRail(MediaRail shelf, RailView view, RowView row)
    {
        if (IsHome)
        {
            view.SuppressEntryRedirect = () => IsHome;
            shelf.SizeChanged += (_, args) =>
            {
                if (IsHome) row.NoteMeasuredHeight(args.NewSize.Height);
            };
        }
#if DEBUG_SERVER
        view.DebugName = "row" + (_rows.IndexOf(row) + 1);
#endif
        view.Remembered = row.LastFocused;
        view.ItemFocused += (_, item) =>
        {
            if (!IsHome && !_updatingRows && !_returning && _returnFocus.Accepts(item))
            {
                row.LastFocused = item as BrowseTileView;
            }
        };
        // Media cards' presses are the card menu's (CardMenuHost); the view raises the rest (Explore all).
        view.ItemInvoked += OpenCard;
        view.OffsetChanged += QueueHomeArtwork;
        // Home's focus memory: the row stands where the store says (§6.7 rule 4), unless a focus move is placing it now.
        if (IsHome)
        {
            if (!ReferenceEquals(row, _homeFocusMoveRow)) view.PlaceAt(StoredRowItem(row));
            return;
        }
        RestoreModelOffset(row, view);
    }

    /// <summary>Puts a rebuilt row's rail view back on the offset saved when the page left, at once (no layout to wait for).</summary>
    private void RestoreModelOffset(RowView row, RailView view)
    {
        if (_pendingRowOffsets is null || !_pendingRowOffsets.Remove(row.Row.Id, out var offset)) return;
        view.PlaceSaved(offset, row.LastFocused);
#if DEBUG_SERVER
        view.DebugNote("restore", $"saved={Rail.Epx(offset)} card={view.IndexOf(row.LastFocused)}");
#endif
    }

    /// <summary>
    /// RestoreCardFocus for a rail view: the saved offset is placed, the card bound and focused in one pass. A card that moved
    /// far along its row (Continue Watching after playback) is jumped to, scrolling the least that shows it.
    /// </summary>
    private bool RestoreModelCardFocus(RailView view, int rowIndex, BrowseTileView card, bool preserveScroll)
    {
        var returning = _returning;
        _returning = true;
        try
        {
            view.Remembered = card;
            RestoreModelOffset(_rows[rowIndex], view);
            if (!view.FocusItem(card, FocusState.Programmatic)) return false;
            // Focusing a card that already had focus raises no GotFocus: its treatment is put on here.
            if (view.ContainerFor(card) is { } container) ApplyTileFocus(container, focused: true);
#if DEBUG_SERVER
            view.DebugNote("shown", $"card={view.IndexOf(card)}");
            if (DebugHomeReturnTiming.Shared.IsActive) DebugHomeReturnTiming.Shared.MarkFocused(DebugCardContainers());
#endif
            if (!preserveScroll) PinRow(view);
            if (card is CardView media) ShowMarquee(media);
            return true;
        }
        finally
        {
            _returning = returning;
        }
    }
}
