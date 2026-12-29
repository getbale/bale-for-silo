using System.Text.RegularExpressions;

namespace Bale.Core.Tests;

// Source-contract checks for the reviewed FFmpeg source patches applied by build-ffmpeg-native.ps1.
public class NativeFfmpegPatchTests
{
    private static readonly string PatchDirectory = Path.Combine(AppContext.BaseDirectory, "ffmpeg-native-patches");

    // Each patch with the only FFmpeg files it may change (its patch set's allowed files).
    private static readonly Dictionary<string, string[]> AllowedFiles = new()
    {
        ["0001-libdav1d-user-picture-buffers.patch"] = new[] { "libavcodec/libdav1d.c" },
        ["0002-libavutil-heap-byte-count.patch"] = new[] { "libavutil/mem.c", "libavutil/mem.h" },
    };

    [Fact]
    public void PatchesTouchOnlyTheAllowedFfmpegFiles()
    {
        var patches = Directory.GetFiles(PatchDirectory, "*.patch");
        Assert.Equal(AllowedFiles.Keys.Order(), patches.Select(Path.GetFileName).Order());
        foreach (var patch in patches)
        {
            var text = File.ReadAllText(patch);
            var targets = Regex.Matches(text, @"^\+\+\+ b/(\S+)$", RegexOptions.Multiline).Select(m => m.Groups[1].Value).Distinct();
            Assert.Equal(AllowedFiles[Path.GetFileName(patch)], targets);
            Assert.DoesNotContain("new file mode", text);
            Assert.DoesNotContain("deleted file mode", text);
            Assert.DoesNotContain("\r", text);
        }
    }

    [Fact]
    public void LibDav1dPatchKeepsThePoolFallbackAndChecksTheAllocatorContract()
    {
        var patch = File.ReadAllText(Path.Combine(PatchDirectory, "0001-libdav1d-user-picture-buffers.patch"));
        Assert.Contains("+    if (c->get_buffer2 == avcodec_default_get_buffer2 ||", patch);
        Assert.Contains("+    if (libdav1d_user_picture(c, p, format, w, h) >= 0)", patch);
        Assert.Contains("+        frame->linesize[1] != frame->linesize[2])", patch);
        Assert.Contains("+            plane_size[i] + DAV1D_PICTURE_ALIGNMENT > (size_t)(end - frame->data[i]))", patch);
        Assert.Contains("+    s.allocator.cookie = c;", patch);
    }

    [Fact]
    public void HeapCountPatchCountsEveryAlignedAllocationAndExportsTheTotal()
    {
        var patch = File.ReadAllText(Path.Combine(PatchDirectory, "0002-libavutil-heap-byte-count.patch"));
        Assert.Contains("+uint64_t av_bale_heap_bytes(void);", patch);
        Assert.Contains("     ptr = _aligned_malloc(size, ALIGN);\n+    bale_heap_add(ptr);", patch);
        Assert.Contains("+    bale_heap_sub(ptr);\n     ret = _aligned_realloc(ptr, size + !size, ALIGN);", patch);
        Assert.Contains("+    bale_heap_add(ret ? ret : ptr);", patch);
        Assert.Contains("+    bale_heap_sub(ptr);\n     _aligned_free(ptr);", patch);
        Assert.Contains("_aligned_msize(ptr, ALIGN, 0)", patch);
    }

    [Fact]
    public void BuildAppliesPatchesBeforeUpstreamBuildAndRecordsThem()
    {
        var build = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "build-ffmpeg-native.ps1.txt"));
        Assert.Contains("'p1' = @{ Patches = @('0001-libdav1d-user-picture-buffers.patch'); Allowed = @('libavcodec/libdav1d.c') }", build);
        Assert.Contains("'p2' = @{ Patches = @('0002-libavutil-heap-byte-count.patch'); Allowed = @('libavutil/mem.c', 'libavutil/mem.h') }", build);
        // An empty revision builds stock FFmpeg (9.1, 2026-11-25); a set one must be a known patch set.
        Assert.Contains("throw \"Unknown FFmpeg source patch set: $PatchRevision\"", build);
        Assert.Contains("[ValidateSet('8.1.2', '9.1')][string]$FfmpegVersion", build);
        Assert.Contains("throw \"The FFmpeg n$FfmpegVersion tag no longer resolves to the reviewed commit\"", build);
        Assert.True(build.IndexOf("Invoke-Git $ffmpeg @('apply', $patch.FullName)", StringComparison.Ordinal)
            < build.IndexOf("-File ./Build-FFmpeg.ps1", StringComparison.Ordinal));
        Assert.Contains("FFmpeg source patch set:", build);
        Assert.Contains("throw \"FFmpeg source patch has CRLF line endings: $($patch.Name)\"", build);
        Assert.Contains("Copy-Item $patch.FullName (Join-Path $output $patch.Name)", build);
        var workflow = File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "ffmpeg-native.yml.txt"));
        Assert.Contains("-PatchRevision $env:PATCH_REVISION -FfmpegVersion $env:FFMPEG_VERSION", workflow);
        Assert.Contains("if: ${{ inputs.publish }}", workflow);
    }
}
