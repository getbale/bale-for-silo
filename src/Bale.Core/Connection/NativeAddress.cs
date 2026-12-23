using System.Text;

namespace Bale.Core.Connection;

internal static class NativeAddress
{
    /// <summary>
    /// The address as the native library needs it: a host name with letters outside ASCII in its ASCII (punycode) form,
    /// everything else exactly as in <see cref="Uri.AbsoluteUri"/>, since a query can be signed.
    /// </summary>
    internal static string Of(Uri uri)
    {
        var address = uri.AbsoluteUri;
        var host = uri.Host;
        if (Ascii.IsValid(host)) return address;
        // Nothing but the scheme and user information (always escaped) comes before the host.
        var start = address.IndexOf(host, StringComparison.Ordinal);
        return start < 0 ? address : string.Concat(address.AsSpan(0, start), uri.IdnHost, address.AsSpan(start + host.Length));
    }

    /// <summary>The same for a server's address (<see cref="ServerAddress.ToBaseUrl"/>), which has no slash at its end.</summary>
    internal static string OfServer(string server) => Of(new Uri(server)).TrimEnd('/');
}
