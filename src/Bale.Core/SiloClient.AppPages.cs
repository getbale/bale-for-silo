using Bale.Core.Connection;
using Bale.Core.Native;

namespace Bale.Core;

public sealed partial class SiloClient
{
    /// <summary>
    /// The client of the server that the app works with, with the login that Rust opened there. Null: there is none. For the
    /// player: nothing here changes who is signed in.
    /// </summary>
    /// <param name="before">The one until now, which stays as long as the server is the same one.</param>
    public static SiloClient? OfApp(SiloClient? before, ClientIdentity identity, int detailBackdropWidth)
    {
        if (BaleCoreApi.OfApp() is not { } native) return null;
        if (before?._native.IsSameAs(native) == true)
        {
            native.Dispose();
            before.ForgetReadChoices();
            return before;
        }
        return new(AppSession.Server!, native, identity, detailBackdropWidth);
    }

    /// <summary><see cref="PlayerFace.Open"/>, which reads as the acting profile.</summary>
    internal unsafe int OpenPlayerFace(BaleCorePage title, byte[] start, PlayerFace.HostCalls* calls, ulong* player) =>
        _native.OpenPlayerFace(title, start, calls, player);
}
