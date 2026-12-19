using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace Bale.Core.Native;

// Catalog sort, grid paging and library browse state (native/bale-core/src/catalog_browse.rs and
// abi_catalog_browse.rs). Only ids and paging flags cross; cards, continuations and error text stay
// here. Ids cross as UTF-16 so de-duplication matches StringComparer.Ordinal exactly.

internal sealed record CatalogSortFieldDto(
    string Label,
    string Wire,
    bool DescendingByDefault,
    bool Personalized,
    int DirectionStyle,
    string? RatingSource);

internal sealed record CatalogSortRelevanceDto(int Kind, int Scope);

[StructLayout(LayoutKind.Sequential)]
internal struct NativeCatalogGridSnapshot
{
    public int Generation;
    public int Count;
    public byte HasContinuation;
    public byte HasLoaded;
    public byte IsLoading;
    public byte Unavailable;
    public byte Error;
    public byte LoadMoreError;
    public byte HasCollectionSections;
    private byte _pad;
}

[StructLayout(LayoutKind.Sequential)]
internal struct NativeLibraryBrowseSnapshot
{
    public int Generation;
    public int Count;
    public byte HasQuery;
    public byte HasContinuation;
    public byte IsLoading;
    public byte IsLoadingMore;
    public byte Error;
    /// <summary>0 null, 1 false, 2 true.</summary>
    public byte LibraryHasItems;
    private byte _pad0;
    private byte _pad1;
}

internal sealed class CatalogGridHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreCatalogBrowse.bale_core_catalog_grid_destroy(handle); return true; }
}

internal sealed class LibraryBrowseHandle() : SafeHandleZeroOrMinusOneIsInvalid(true)
{
    protected override bool ReleaseHandle() { BaleCoreCatalogBrowse.bale_core_library_browse_destroy(handle); return true; }
}

internal static unsafe partial class BaleCoreCatalogBrowse
{
    private const string Library = "bale_core";

    public const byte FailStale = 0;
    public const byte FailErrorSet = 2;

    private const int LayoutOk = 0;
    private const int LayoutDivideByZero = 1;
    private const int LayoutOverflow = 2;
    private const int LayoutClampRange = 3;

    /// <summary>
    /// Lone surrogates can't cross as JSON (the writer rejects them). Every text these calls compare
    /// is matched against ASCII names, which U+FFFD never matches either, so replacing them keeps
    /// the answer.
    /// </summary>
    public static string? Scrub(string? value)
    {
        if (value is null) return null;
        foreach (var c in value)
        {
            if (char.IsSurrogate(c)) return System.Text.Encoding.UTF8.GetString(System.Text.Encoding.UTF8.GetBytes(value));
        }
        return value;
    }

    public static CatalogGridHandle CreateGrid()
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_catalog_grid_create();
    }

    public static LibraryBrowseHandle CreateLibrary()
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_library_browse_create();
    }

    /// <summary>Packs ids into one UTF-16 buffer with a length each.</summary>
    public static (char[] Units, uint[] Lengths) Pack(IReadOnlyList<string> ids)
    {
        var total = 0;
        foreach (var id in ids) total = checked(total + id.Length);
        var units = new char[total];
        var lengths = new uint[ids.Count];
        var at = 0;
        for (var i = 0; i < ids.Count; i++)
        {
            ids[i].CopyTo(0, units, at, ids[i].Length);
            lengths[i] = (uint)ids[i].Length;
            at += ids[i].Length;
        }
        return (units, lengths);
    }

    public static double RestingOffset(int index, int count, int columns, double pitch, double lead, double current, double? destination)
    {
        BaleCoreNative.EnsureLoaded();
        double offset;
        int first, last;
        var status = bale_core_catalog_grid_resting_offset(index, count, columns, pitch, lead, current, destination ?? 0,
            Convert.ToByte(destination.HasValue), &offset, &first, &last);
        return status switch
        {
            LayoutOk => offset,
            LayoutDivideByZero => throw new DivideByZeroException(),
            LayoutOverflow => throw new OverflowException(),
            // Math.Clamp's own exception for min > max.
            LayoutClampRange => throw new ArgumentException($"'{(double)first}' cannot be greater than {(double)last}."),
            _ => throw new BaleCoreException($"bale_core_catalog_grid_resting_offset failed ({status})."),
        };
    }

    public static (double ItemWidth, double CardWidth)? Measure(double availableWidth, int columns, double itemMargin)
    {
        BaleCoreNative.EnsureLoaded();
        double item, card;
        return bale_core_catalog_grid_measure(availableWidth, columns, itemMargin, &item, &card) == LayoutOk ? (item, card) : null;
    }

    public static int Move(int index, int count, int columns, int direction)
    {
        BaleCoreNative.EnsureLoaded();
        return bale_core_catalog_grid_move(index, count, columns, direction);
    }

    public static bool MatchesMediaScope(string? scope, string? type)
    {
        BaleCoreNative.EnsureLoaded();
        fixed (char* s = scope)
        fixed (char* t = type)
        {
            return bale_core_section_matches_media_scope((ushort*)s, (nuint)(scope?.Length ?? 0), Convert.ToByte(scope is not null),
                (ushort*)t, (nuint)(type?.Length ?? 0), Convert.ToByte(type is not null)) != 0;
        }
    }

    [DllImport(Library, ExactSpelling = true)] public static extern CatalogGridHandle bale_core_catalog_grid_create();
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_catalog_grid_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_catalog_grid_begin(CatalogGridHandle handle, NativeCatalogGridSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_catalog_grid_begin_more(CatalogGridHandle handle, byte retry, NativeCatalogGridSnapshot* output);
    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_catalog_grid_apply(CatalogGridHandle handle, int generation, byte append, ushort* units, nuint unitsLength,
        uint* lengths, nuint count, byte collectionSections, byte hasContinuation, byte* added, NativeCatalogGridSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_catalog_grid_fail(CatalogGridHandle handle, int generation, byte append, byte notFound, NativeCatalogGridSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_catalog_grid_index_of(CatalogGridHandle handle, ushort* id, nuint length);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_catalog_grid_replace(CatalogGridHandle handle, int index, ushort* id, nuint length);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_catalog_grid_stop_loading(CatalogGridHandle handle, NativeCatalogGridSnapshot* output);

    [DllImport(Library, ExactSpelling = true)] public static extern LibraryBrowseHandle bale_core_library_browse_create();
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_library_browse_destroy(nint handle);
    [DllImport(Library, ExactSpelling = true)] public static extern void bale_core_library_browse_begin(LibraryBrowseHandle handle, NativeLibraryBrowseSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_library_browse_begin_more(LibraryBrowseHandle handle, NativeLibraryBrowseSnapshot* output);
    [DllImport(Library, ExactSpelling = true)]
    public static extern byte bale_core_library_browse_apply(LibraryBrowseHandle handle, int generation, byte append, ushort* units, nuint unitsLength,
        uint* lengths, nuint count, byte hasContinuation, byte libraryHasItems, byte* added, NativeLibraryBrowseSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern byte bale_core_library_browse_fail(LibraryBrowseHandle handle, int generation, NativeLibraryBrowseSnapshot* output);
    [DllImport(Library, ExactSpelling = true)] public static extern int bale_core_library_browse_index_of(LibraryBrowseHandle handle, ushort* id, nuint length);

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_catalog_grid_resting_offset(int index, int count, int columns, double pitch, double lead, double current,
        double destination, byte hasDestination, double* output, int* first, int* last);
    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_core_catalog_grid_measure(double availableWidth, int columns, double itemMargin, double* item, double* card);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_core_catalog_grid_move(int index, int count, int columns, int direction);
    [DllImport(Library, ExactSpelling = true)]
    private static extern byte bale_core_section_matches_media_scope(ushort* scope, nuint scopeLength, byte hasScope, ushort* kind, nuint kindLength, byte hasKind);
}
