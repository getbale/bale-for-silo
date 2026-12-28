using Bale.Core.Native;

namespace Bale.Core;

public sealed partial class SiloClient
{
    /// <summary>The pages from now on read with the login of <paramref name="client"/>. Null: no server is open.</summary>
    public static void OpenForPages(SiloClient? client)
    {
        if (client is null) BaleCoreApi.OpenNoneForPages();
        else client._native.OpenForPages();
    }

    /// <summary>Who may request what: the number that the shell and the Requests pages need.</summary>
    public long RequestsViewer => Requests.Viewer;

    /// <summary><see cref="PlayerFace.Open"/>, which reads as the acting profile.</summary>
    internal unsafe int OpenPlayerFace(BaleCorePage title, byte[] start, PlayerFace.HostCalls* calls, ulong* player) =>
        _native.OpenPlayerFace(title, start, calls, player);
}
