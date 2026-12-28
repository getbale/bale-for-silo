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
}
