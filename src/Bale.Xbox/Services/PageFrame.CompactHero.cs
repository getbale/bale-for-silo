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
    private bool _releaseHeroAfterFade;
    private bool _compactFade;

    private void PrepareCompactHero(NavigationEventArgs navigation)
    {
        if (!ReferenceEquals(Window.Current?.Content, this)) return;

        Background ??= LayoutV2.Surface;
        var previous = _current?.Child;
        _compactFade = (previous is ShellPage && navigation.Content is DetailPage)
            || (previous is DetailPage && navigation.Content is ShellPage);
        if (navigation.Content is DetailPage detail)
        {
            ReleaseCompactHero();
            _heroOwner = detail;
            detail.OnCompactHeroReady();
        }
        else
        {
            // Keep outgoing artwork through its fade. The player waits for that fade before decoder allocation.
            _releaseHeroAfterFade = _heroLayer is not null;
            _heroOwner = null;
        }
    }

#if DEBUG_SERVER
    /// <summary>The shared hero layer, for bale-debug.sh layout-check (DebugServer.LayoutCheck.cs).</summary>
    internal CompactHeroLayer? DebugHeroLayer => _heroLayer;

#endif
    internal CompactHeroLayer? GetDetailHero(DetailPage detail, bool create = false) =>
        ReferenceEquals(Content, detail) && ReferenceEquals(_heroOwner, detail) ? GetCompactHero(create) : null;

    internal void ClearDetailHero(DetailPage detail)
    {
        if (!ReferenceEquals(_heroOwner, detail)) return;
        ReleaseCompactHero();
        // Retry can republish once its data arrives.
        _heroOwner = detail;
    }

    private CompactHeroLayer? GetCompactHero(bool create)
    {
        if (create && _heroLayer is null && _heroHost is { } host)
        {
            var hero = new CompactHeroLayer();
            hero.ConfigureV2(LayoutV2.Tokens);
            host.Child = hero;
            _heroLayer = hero;
        }
        return _heroLayer;
    }

    private void ReleaseCompactHero()
    {
        _heroLayer?.Release();
        if (_heroHost is { } host) host.Child = null;
        _heroLayer = null;
        _heroOwner = null;
        _releaseHeroAfterFade = false;
    }
}

/// <summary>Data-only provenance for a Detail route initiated by a landing card.</summary>
internal sealed record LandingDetailEntry(string ContentId, string? Type = null);
