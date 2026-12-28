using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// What the default audio output can do with Dolby (bitstream, spatial format, plain mix), for opens, which cannot wait for it. Rust
/// asks, and asks again when the output changes or the app comes back (native/bale-native/src/console/sound.rs); every open does too.
/// </summary>
internal static class DolbyOutputProbe
{
    /// <summary>bale_gpu_dolby_output's last answer (film_opening/sound.rs); null before the first one.</summary>
    internal static int? LastAnswer => ConsoleFacts.Read("sound_output", ConsoleAnswer.Number);

    /// <summary>Returns at once: the answer comes later.</summary>
    internal static void Refresh() => ConsoleFacts.ReadSoundOutput();
}
