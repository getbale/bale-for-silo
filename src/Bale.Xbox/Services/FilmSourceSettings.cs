using Bale.Core.Playback;
using FFmpegInteropX;

namespace Bale.Xbox.Services;

/// <summary>Puts what a film is opened with (<see cref="FilmSettings"/>) into FFmpegInteropX's own configuration.</summary>
internal static class FilmSourceSettings
{
    internal static MediaSourceConfig Config(FilmSettings settings)
    {
        var config = new MediaSourceConfig();
        config.Audio.SystemDecoderAAC = true;
        config.Audio.SystemDecoderMP3 = true;
        config.Subtitles.AutoSelectForcedSubtitles = false;
        config.Video.VideoDecoderMode = settings.Decoder switch
        {
            "system" => VideoDecoderMode.ForceSystemDecoder,
            "software" => VideoDecoderMode.ForceFFmpegSoftwareDecoder,
            _ => VideoDecoderMode.Automatic,
        };
        if (settings.Hdr is { } hdr) config.Video.HdrSupport = hdr ? HdrSupport.Enabled : HdrSupport.Disabled;
        if (settings.DecoderThreads is { } threads) config.Video.MaxDecoderThreads = threads;
        config.General.FastSeek = settings.FastSeek;
        if (!settings.AutoExtendDuration) config.General.AutoExtendDuration = false;
        if (settings.ReadAhead is { } ahead)
        {
            config.General.ReadAheadBufferEnabled = ahead.Enabled;
            if (ahead.Enabled)
            {
                config.General.ReadAheadBufferSize = ahead.Bytes;
                config.General.ReadAheadBufferDuration = TimeSpan.FromSeconds(ahead.Seconds);
            }
        }
        if (settings.ReadSize is { } size) config.General.FileStreamReadSize = size;
        foreach (var option in settings.Options) config.FFmpegOptions[option[0]] = option[1];
        return config;
    }
}
