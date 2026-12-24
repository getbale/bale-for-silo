using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>Turns what a user typed into a Silo server base address.</summary>
public static class ServerAddress
{
    /// <summary>
    /// Accepts "silo.example.com", "https://silo.example.com/" or "http://192.168.1.10:8080".
    /// A missing scheme means https. The result never ends in a slash.
    /// </summary>
    public static bool TryParse(string? input, out Uri address)
    {
        address = null!;
        if (BaleCoreConnection.TryParseServerAddress(input) is not { } normalized
            || !Uri.TryCreate(normalized, UriKind.Absolute, out var parsed))
        {
            return false;
        }
        address = parsed;
        return true;
    }

    /// <summary>The form that every request's address begins with: no trailing slash.</summary>
    public static string ToBaseUrl(Uri address) => BaleCoreConnection.ToBaseUrl(address.ToString());
}
