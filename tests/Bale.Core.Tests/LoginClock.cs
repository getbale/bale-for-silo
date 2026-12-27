using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>Sets the time by which a client's login ends: Rust reads the system's.</summary>
internal static class LoginClock
{
    public static SiloClient At(this SiloClient client, DateTimeOffset time)
    {
        client.Calls.ChangeLogin("set_time", json => json.WriteNumber("time", time.ToUnixTimeMilliseconds()));
        return client;
    }
}
