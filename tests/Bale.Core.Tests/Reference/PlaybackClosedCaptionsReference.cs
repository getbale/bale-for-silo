using Bale.Core.Api.Models;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests.Reference;

internal sealed class PlaybackClosedCaptionsReference
{
    public const int TrackIndex = -2;
    public const string Title = "CC";
    public const uint Channels = 4;
    public const uint SeenChannels = 0xF;

    public uint Channel { get; private set; } = 1;
    public uint Found { get; private set; }
    public bool Discovered => Found != 0;
    public bool AllFound => Found == SeenChannels;
    public bool Selected { get; private set; }
    public bool Offered => Discovered || Selected;
    private uint Listed => Found | (Selected ? SeenBit(Channel) : 0);

    public static bool IsChannel(uint channel) => channel is >= 1 and <= Channels;

    public static int TrackIndexOf(uint channel) => IsChannel(channel)
        ? TrackIndex - (int)(channel - 1)
        : throw new ArgumentOutOfRangeException(nameof(channel), channel, "CEA-608 has the channels CC1 to CC4.");

    public static uint? ChannelOf(int trackIndex) =>
        trackIndex is <= TrackIndex and > TrackIndex - (int)Channels ? (uint)(TrackIndex - trackIndex) + 1 : null;

    public static string Names(uint seen) => string.Join(',',
        Enumerable.Range(1, (int)Channels).Where(channel => (seen & SeenBit((uint)channel)) != 0).Select(channel => $"cc{channel}"));

    private static uint SeenBit(uint channel) => 1u << (int)(channel - 1);

    public static bool Taps(PlaybackRouteDecision route)
    {
        ArgumentNullException.ThrowIfNull(route);
        return route.UseFfmpeg && route.VideoCodec is "h264" or "hevc" or "mpeg2video";
    }

    public static bool ServerSubtitleShows(PlaybackPlan? plan) =>
        plan?.SelectedTracks?.Subtitle is { } subtitle && (!string.IsNullOrEmpty(subtitle.Id) || subtitle.Index is >= 0);

    public bool Offers(uint channel) => IsChannel(channel) && (Found & SeenBit(channel)) != 0;

    public string TitleOf(uint channel) => channel == 1 && Listed == SeenBit(1) ? Title : $"CC{channel}";

    public uint Observe(uint seen)
    {
        var found = seen & SeenChannels & ~Found;
        Found |= found;
        return found;
    }

    public IReadOnlyList<PlaybackSelectorOption> WithEntries(IReadOnlyList<PlaybackSelectorOption> options)
    {
        ArgumentNullException.ThrowIfNull(options);
        if (!Offered) return options;
        var rows = Selected ? options.Select(option => option.IsSelected ? option with { IsSelected = false } : option) : options;
        var entries = Enumerable.Range(1, (int)Channels).Select(channel => (uint)channel)
            .Where(channel => (Listed & SeenBit(channel)) != 0)
            .Select(channel => new PlaybackSelectorOption(TitleOf(channel), string.Empty, Selected && channel == Channel,
                TrackIndex: TrackIndexOf(channel)));
        return [.. rows, .. entries];
    }

    public bool Pick(uint channel, PlaybackPlan? plan)
    {
        if (!IsChannel(channel)) throw new ArgumentOutOfRangeException(nameof(channel), channel, "CEA-608 has the channels CC1 to CC4.");
        Channel = channel;
        Selected = true;
        return ServerSubtitleShows(plan);
    }

    public bool PickTrack(int index)
    {
        if (ChannelOf(index) is not null) throw new ArgumentOutOfRangeException(nameof(index), "A CC row is picked with Pick.");
        if (index >= 0 || !Selected) return false;
        Selected = false;
        return true;
    }

    public bool PlanPlays(PlaybackPlan? plan)
    {
        if (Selected && ServerSubtitleShows(plan)) Selected = false;
        return Selected;
    }
}
