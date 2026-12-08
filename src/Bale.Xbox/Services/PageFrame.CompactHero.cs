using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox.Services;

public sealed partial class PageFrame
{
    private Border? _heroHost;
    private CompactHeroLayer? _heroLayer;
    private Page? _heroOwner;
    private WeakReference<BrowsePage>? _heroLanding;
    private bool _releaseHeroAfterFade;
    private bool _compactFade;

    private void PrepareCompactHero(NavigationEventArgs navigation)
    {
#if DEBUG_SERVER
        if (!LayoutV2.Enabled || !ReferenceEquals(Window.Current?.Content, this)) return;

        Background ??= new Windows.UI.Xaml.Media.SolidColorBrush(Windows.UI.Colors.Black);
        var previous = _current?.Child;
        _compactFade = (previous is ShellPage && navigation.Content is DetailPage)
            || (previous is DetailPage && navigation.Content is ShellPage);
        if (navigation.Content is DetailPage detail)
        {
            if (_heroOwner is BrowsePage browse
                && navigation.Parameter is LandingDetailEntry entry
                && HeroLayerHandoff.CanReuse(_heroLayer?.ContentId, entry.ContentId,
                    fromVisibleLanding: previous is ShellPage shell && shell.HasLandingPage(browse)))
            {
                browse.DetachLandingSynopsisForHandoff();
                _heroLanding = new(browse);
                _heroOwner = detail;
                DebugUiMemory.State.Count(DebugUiCounter.HeroLayerReuse);
                detail.OnCompactHeroReady();
                return;
            }

            ReleaseCompactHero();
            _heroOwner = detail;
            detail.OnCompactHeroReady();
        }
        else if (navigation.NavigationMode == NavigationMode.Back && navigation.Content is ShellPage returning
            && _heroLanding is { } landing && landing.TryGetTarget(out var origin) && returning.HasLandingPage(origin)
            && _heroLayer is { } hero)
        {
            _heroLanding = null;
            _heroOwner = origin;
            hero.ReturnToLanding();
            DebugUiMemory.State.Count(DebugUiCounter.HeroLayerReuse);
        }
        else
        {
            // Keep outgoing artwork through its fade. The player waits for that fade before decoder allocation.
            _releaseHeroAfterFade = _heroLayer is not null;
            _heroOwner = null;
            _heroLanding = null;
        }
#endif
    }

#if DEBUG_SERVER
    /// <summary>The shared hero layer, for bale-debug.sh layout-check (DebugServer.LayoutCheck.cs).</summary>
    internal CompactHeroLayer? DebugHeroLayer => _heroLayer;

#endif
    internal CompactHeroLayer? GetLandingHero(BrowsePage browse, bool create = false)
    {
        if (Content is not ShellPage shell || !shell.HasLandingPage(browse)) return null;
        if (create && !ReferenceEquals(_heroOwner, browse))
        {
            ReleaseCompactHero();
            _heroOwner = browse;
        }
        return ReferenceEquals(_heroOwner, browse) ? GetCompactHero(create) : null;
    }

    internal CompactHeroLayer? GetDetailHero(DetailPage detail, bool create = false) =>
        ReferenceEquals(Content, detail) && ReferenceEquals(_heroOwner, detail) ? GetCompactHero(create) : null;

    internal bool KeepsLandingArt(DetailPage detail) => ReferenceEquals(_heroOwner, detail) && _heroLanding is not null;

    internal void ClearLandingHero(BrowsePage browse)
    {
        if (ReferenceEquals(_heroOwner, browse)) ReleaseCompactHero();
    }

    internal void ClearDetailHero(DetailPage detail)
    {
        if (!ReferenceEquals(_heroOwner, detail)) return;
        ReleaseCompactHero();
        // Retry can republish once its data arrives.
        _heroOwner = detail;
    }

    private CompactHeroLayer? GetCompactHero(bool create)
    {
#if DEBUG_SERVER
        if (create && _heroLayer is null && _heroHost is { } host && LayoutV2.Enabled)
        {
            var hero = new CompactHeroLayer();
            hero.ConfigureV2(LayoutV2.Tokens);
            host.Child = hero;
            _heroLayer = hero;
        }
#endif
        return _heroLayer;
    }

    private void ReleaseCompactHero()
    {
        _heroLayer?.Release();
        if (_heroHost is { } host) host.Child = null;
        _heroLayer = null;
        _heroOwner = null;
        _heroLanding = null;
        _releaseHeroAfterFade = false;
    }
}

/// <summary>Data-only provenance for a Detail route initiated by a landing card.</summary>
internal sealed record LandingDetailEntry(string ContentId, string? Type = null);
