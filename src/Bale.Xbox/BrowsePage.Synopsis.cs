using Bale.Xbox.Controls;
using Bale.Xbox.Services;

namespace Bale.Xbox;

public sealed partial class BrowsePage
{
    private CompactHeroLayer? _landingSynopsisHero;

    /// <summary>
    /// A landing's info box stays outside the focus order (ui-spec B.1, behavior-spec PM-*). Landing cards open the reader through
    /// their menu. The hero layer is shared with Detail, which sets its own focus state on the
    /// same button, so a landing clears that state whenever it takes the hero.
    /// </summary>
    private void AttachLandingSynopsis(CompactHeroLayer? hero)
    {
        if (_landingSynopsisHero is { } old) MakeUnfocusable(old);
        _landingSynopsisHero = hero;
        if (hero is not null) MakeUnfocusable(hero);
    }

    internal void DetachLandingSynopsisForHandoff() => AttachLandingSynopsis(null);

    private static void MakeUnfocusable(CompactHeroLayer hero)
    {
        var button = hero.EditorialBlock.OverviewButton;
        button.IsTabStop = button.IsHitTestVisible = false;
        hero.IsHitTestVisible = hero.EditorialBlock.IsHitTestVisible = false;
    }
}
