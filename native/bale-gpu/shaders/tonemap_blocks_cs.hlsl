// SPDX-License-Identifier: BSD-2-Clause
// The picture stage in one compute pass, for an output as large as the visible source and (BALE_HALF) for one
// of exactly half its size: the default math of the two pixel passes (tonemap_common.hlsli; the reference is
// src/tonemap/cpu.rs) with each source pixel read and evaluated once, and nothing written in between.
// Ported from rav1g's display pass (libav1/dx/shaders/display_pass.hlsl, v0.9.0-alpha.10) to D3D11, texture
// inputs and this stage's own curve and constants.
//
// - A group is 256 threads and 64x64 output pixels; a thread makes four quads of 2x2 output pixels, one below
//   the other.
// - A quad's reads stand together, before its arithmetic, with nothing to decide between them: the input's
//   depth, range, matrix and siting are constants of the arithmetic.
// - The input chroma's Catmull-Rom needs a window of 5x5 samples around a quad (BALE_HALF: 6x6). Each row of it is
//   filtered across as it is read and handed on to the quad below, which reads only the row (two rows) it adds.
// - PQ's EOTF and BT.2390's gain are tables in group memory (src/tonemap/tables.rs): three EOTFs and a curve a
//   source pixel are most of the arithmetic otherwise.
// - The gain goes into the sum of an output pixel's footprint; BT.2020 to BT.709, the clip and the encode follow
//   once per output pixel.
// - An output chroma sample mixes the column to its left, which is the neighbour thread's: it comes through group
//   memory, and for the tile's first column from an extra step of 32 threads.
//
// Builds, not branches, for the source's transfer (BALE_MODE: 0 PQ, 1 SDR, 2 HLG, as cpu::MODE_*) and the size.

Texture2DArray<uint> input_y : register(t0);
Texture2DArray<uint2> input_uv : register(t1);
Buffer<float4> tables : register(t2);
SamplerState point_clamp : register(s0);
RWTexture2D<uint> output_y : register(u0);
RWTexture2D<uint2> output_uv : register(u1);

// Matches blocks::Constants.
cbuffer Blocks : register(b0) {
    int2 out_size;      // the output's size, even
    int2 last_chroma;   // the last visible column and row of the input chroma
    float2 texel;       // 1 / the size of the input luma's texture
    uint in_shift;      // input words to codes: 0 NV12, 6 P010
    uint out_shift;     // output codes to words: 0 NV12, 6 P010
    float4 to_ycc;      // input codes to Y' (scale, offset) and to Cb and Cr (scale, offset)
    float4 to_rgb;      // R' = Y' + x Cr, B' = Y' + y Cb, G' = Y' + z Cb + w Cr
    // Catmull-Rom at a luma column or row 2t (taps t-2 .. t+1) and 2t+1 (taps t-1 .. t+2) of chroma sample t.
    float4 even_x;
    float4 odd_x;
    float4 even_y;
    float4 odd_y;
    float2 chroma_range; // the input's valid chroma codes: Catmull-Rom overshoots
    float2 light_range;  // the late clip: 0 to 1, or for BT.709 SDR (scaled only) the encode's own -3 to 3
    // The footprint's sum to the output pixel's display-linear BT.709.
    float3 to_red;
    uint dither_mask;    // NV12: every bit of the R2 threshold, P010: none
    float3 to_green;
    uint dither_or;      // the threshold's lowest bit (NV12), or 1/2 (P010), over 512
    float3 to_blue;
    float unused;
    float4 gain_low;     // tables::Place: start, per interval, intervals
    float4 gain_high;
    float4 out_luma;     // code = clamp(floor(x + y v + t), z, w)
    float4 out_chroma;
};

#define THREADS 256
#define TILE 64
#define EOTF_ENTRIES 157 // tables::EOTF_N + 1
#if BALE_MODE == 0
#define TABLE_ENTRIES 254 // and tables::GAIN_PQ + 1
#define GAIN_FIRST EOTF_ENTRIES
#elif BALE_MODE == 2
#define TABLE_ENTRIES 129 // tables::GAIN_HLG + 1
#define GAIN_FIRST 0
#endif

#ifdef TABLE_ENTRIES
groupshared float4 table[TABLE_ENTRIES];
#endif
groupshared float3 right_column[2 * THREADS]; // [quad's parity][thread]: 1/8 of the sum of its quad's right column
groupshared float3 edge_column[TILE];         // the output column left of the tile

// v (never negative) with the sign of e: the transfers are decoded with the sign kept.
float3 with_sign(float3 v, float3 e) { return asfloat(asuint(v) | (asuint(e) & 0x80000000u)); }

#ifdef TABLE_ENTRIES
float cubic(uint entry, float t) {
    float4 c = table[entry];
    return mad(t, mad(t, mad(t, c.w, c.z), c.y), c.x);
}
// What light is multiplied by, for the pixel's brightest channel: its PQ signal, or for HLG log2 of its nits.
float tone_gain(float x) {
    float place = gain_low.z * saturate((x - gain_low.x) * gain_low.y)
                + gain_high.z * saturate((x - gain_high.x) * gain_high.y);
    return cubic(GAIN_FIRST + uint(place), frac(place));
}
#endif

#if BALE_MODE == 0
float3 pq_nits(float3 signal) {
    float3 place = min(min(signal * 1024.0, signal * 128.0 + 28.0), float(EOTF_ENTRIES - 1));
    uint3 entry = uint3(place);
    float3 t = frac(place);
    return float3(cubic(entry.x, t.x), cubic(entry.y, t.y), cubic(entry.z, t.z));
}
float3 display_light(float3 e) {
    return with_sign(pq_nits(abs(e)), e) * tone_gain(max(e.r, max(e.g, e.b)));
}
#elif BALE_MODE == 1
float3 display_light(float3 e) { return with_sign(pow(abs(min(abs(e), 1.5)), 2.4), e); }
#else
float3 display_light(float3 e) {
    float3 m = min(abs(e), 1.0);
    float3 scene = with_sign(m <= 0.5 ? m * m / 3.0 : (exp((m - 0.55991073) / 0.17883277) + 0.28466892) / 12.0, e);
    float ys = max(dot(float3(0.2627, 0.6780, 0.0593), scene), 0.0);
    float3 nits = scene * (1000.0 * pow(ys, 0.2));
    return nits * tone_gain(log2(max(max(nits.r, max(nits.g, nits.b)), 1e-30)));
}
#endif

// The light of a source pixel on the display, in the source's primaries, from its Y' and its chroma codes.
float3 source_light(float y, float2 codes) {
    float2 uv = codes * to_ycc.z + to_ycc.w;
    return display_light(float3(y + to_rgb.x * uv.y, y + to_rgb.z * uv.x + to_rgb.w * uv.y, y + to_rgb.y * uv.x));
}

// Four source pixels in the order a gather gives them: x (0, 1), y (1, 1), z (1, 0), w (0, 0).
uint4 gather_luma(int2 p) {
    // The four texels are p to p + 1, whether the GPU takes a gather's corner as a bilinear read's (p + 1 at the
    // middle) or, as older ones do for integers, as the nearest texel (p itself).
    return input_y.GatherRed(point_clamp, float3((float2(p) + 0.75) * texel, 0.0));
}
float4 luma_signal(uint4 words) { return float4(words >> in_shift) * to_ycc.x + to_ycc.y; }

float3 to_bt709(float3 sum) { return float3(dot(to_red, sum), dot(to_green, sum), dot(to_blue, sum)); }

float4 catmull_rom(float4 a, float4 b, float4 c, float4 d, float4 weights) {
    return weights.x * a + weights.y * b + weights.z * c + weights.w * d;
}
float2 catmull_rom(float2 a, float2 b, float2 c, float2 d, float4 weights) {
    return weights.x * a + weights.y * b + weights.z * c + weights.w * d;
}

// The window's columns, from two left of the quad's first chroma sample on, and its rows, likewise.
#ifdef BALE_HALF
#define COLUMNS 6
#else
#define COLUMNS 5
#endif
struct ChromaRead {
    uint2 words[COLUMNS];
};
// A row of the window filtered across: Cb and Cr at the quad's source columns 0 and 1, and (BALE_HALF) 2 and 3.
struct ChromaRow {
    float4 left;
#ifdef BALE_HALF
    float4 right;
#endif
};

// The samples of row y from column x on; outside the visible picture the edge's.
ChromaRead read_chroma(int x, int y) {
    ChromaRead read;
    int row = clamp(y, 0, last_chroma.y);
    [unroll] for (int i = 0; i < COLUMNS; i++)
        read.words[i] = input_uv.Load(int4(clamp(x + i, 0, last_chroma.x), row, 0, 0));
    return read;
}
ChromaRow filter_across(ChromaRead read) {
    float2 c[COLUMNS];
    [unroll] for (int i = 0; i < COLUMNS; i++) c[i] = float2(read.words[i] >> in_shift);
    ChromaRow row;
    row.left = float4(catmull_rom(c[0], c[1], c[2], c[3], even_x), catmull_rom(c[1], c[2], c[3], c[4], odd_x));
#ifdef BALE_HALF
    row.right = float4(catmull_rom(c[1], c[2], c[3], c[4], even_x), catmull_rom(c[2], c[3], c[4], c[5], odd_x));
#endif
    return row;
}
// Four rows filtered down to a source row's chroma codes.
ChromaRow filter_down(ChromaRow a, ChromaRow b, ChromaRow c, ChromaRow d, float4 weights) {
    ChromaRow row;
    row.left = clamp(catmull_rom(a.left, b.left, c.left, d.left, weights), chroma_range.x, chroma_range.y);
#ifdef BALE_HALF
    row.right = clamp(catmull_rom(a.right, b.right, c.right, d.right, weights), chroma_range.x, chroma_range.y);
#endif
    return row;
}

// The rows a quad hands to the one below: the last four of its window.
struct ChromaWindow {
    ChromaRow rows[4];
};
// Display-linear BT.709: column, row.
struct Quad {
    float3 p00, p10, p01, p11;
};

#ifdef BALE_HALF
// An output pixel from its four source pixels: their Y', and the chroma of the upper two and the lower two.
float3 output_light(float4 y, float4 upper, float4 lower) {
    return to_bt709(source_light(y.w, upper.xy) + source_light(y.z, upper.zw) + source_light(y.x, lower.xy)
                    + source_light(y.y, lower.zw));
}
#endif

// The quad at the output pixel o (even). `whole`: a quad with none above it, which reads its whole window.
Quad make_quad(int2 o, bool whole, inout ChromaWindow window) {
    Quad quad;
#ifdef BALE_HALF
    int2 c = o - 2;
    uint4 y00 = gather_luma(2 * o);
    uint4 y10 = gather_luma(2 * o + int2(2, 0));
    uint4 y01 = gather_luma(2 * o + int2(0, 2));
    uint4 y11 = gather_luma(2 * o + int2(2, 2));
    ChromaRead new4 = read_chroma(c.x, c.y + 4);
    ChromaRead new5 = read_chroma(c.x, c.y + 5);
#else
    int2 c = (o >> 1) - 2;
    uint4 y = gather_luma(o);
    ChromaRead new4 = read_chroma(c.x, c.y + 4);
#endif
    [branch] if (whole) {
        ChromaRead old[4];
        [unroll] for (int i = 0; i < 4; i++) old[i] = read_chroma(c.x, c.y + i);
        [unroll] for (int j = 0; j < 4; j++) window.rows[j] = filter_across(old[j]);
    }
    ChromaRow row4 = filter_across(new4);
    ChromaRow uv0 = filter_down(window.rows[0], window.rows[1], window.rows[2], window.rows[3], even_y);
    ChromaRow uv1 = filter_down(window.rows[1], window.rows[2], window.rows[3], row4, odd_y);
#ifdef BALE_HALF
    ChromaRow row5 = filter_across(new5);
    ChromaRow uv2 = filter_down(window.rows[1], window.rows[2], window.rows[3], row4, even_y);
    ChromaRow uv3 = filter_down(window.rows[2], window.rows[3], row4, row5, odd_y);
    window.rows[0] = window.rows[2];
    window.rows[1] = window.rows[3];
    window.rows[2] = row4;
    window.rows[3] = row5;
    quad.p00 = output_light(luma_signal(y00), uv0.left, uv1.left);
    quad.p10 = output_light(luma_signal(y10), uv0.right, uv1.right);
    quad.p01 = output_light(luma_signal(y01), uv2.left, uv3.left);
    quad.p11 = output_light(luma_signal(y11), uv2.right, uv3.right);
#else
    window.rows[0] = window.rows[1];
    window.rows[1] = window.rows[2];
    window.rows[2] = window.rows[3];
    window.rows[3] = row4;
    float4 signal = luma_signal(y);
    quad.p00 = to_bt709(source_light(signal.w, uv0.left.xy));
    quad.p10 = to_bt709(source_light(signal.z, uv0.left.zw));
    quad.p01 = to_bt709(source_light(signal.x, uv1.left.xy));
    quad.p11 = to_bt709(source_light(signal.y, uv1.left.zw));
#endif
    return quad;
}

// The one late clip and the display's inverse EOTF (BT.1886).
float3 encode(float3 light) {
#if BALE_MODE == 1
    light = clamp(light, light_range.x, light_range.y);
    return with_sign(pow(abs(light), 1.0 / 2.4), light);
#else
    return pow(saturate(light), 1.0 / 2.4);
#endif
}
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

// rav1g's R2 dither (tonemap_math.hlsli, r2_threshold) from a sample's place on the sequence; P010 rounds.
static const uint R2_X = 0xc13fa9a9u;
static const uint R2_Y = 0x91e10da6u;
float4 threshold(uint4 place) { return float4(((place >> 23) & dither_mask) | dither_or) * (1.0 / 512.0); }
uint4 quantize(float4 v, float4 place, float4 range) {
    return uint4(clamp(floor(range.x + range.y * v + place), range.z, range.w)) << out_shift;
}

[numthreads(THREADS, 1, 1)]
void main(uint3 group : SV_GroupID, uint thread : SV_GroupIndex) {
#ifdef TABLE_ENTRIES
    if (thread < TABLE_ENTRIES) table[thread] = tables.Load(thread);
    GroupMemoryBarrierWithGroupSync();
#endif
    uint2 place = uint2(thread % 32u, thread / 32u);
    int2 corner = int2(group.xy) * TILE;
    ChromaWindow window = (ChromaWindow)0;
    // Step -1: the output column left of the tile, two rows for each of the first 32 threads, from the quad there
    // (its right column; at the picture's left edge, which repeats, the left column of the first quad).
    [loop] for (int step = -1; step < 4; step++) {
        bool edge = step < 0;
        int2 o = edge ? int2(max(corner.x - 2, 0), corner.y + 2 * int(thread))
                      : corner + int2(2 * int(place.x), 8 * int(place.y) + 2 * step);
        bool inside = all(o < out_size) && (!edge || thread < TILE / 2);
        float3 own = 0.0;
        float3 right = 0.0;
        [branch] if (inside) {
            Quad quad = make_quad(o, step <= 0, window);
            if (edge) {
                edge_column[2u * thread] = corner.x > 0 ? quad.p10 : quad.p00;
                edge_column[2u * thread + 1u] = corner.x > 0 ? quad.p11 : quad.p01;
            } else {
                float4 v = float4(dot(LUMA, encode(quad.p00)), dot(LUMA, encode(quad.p10)),
                                  dot(LUMA, encode(quad.p01)), dot(LUMA, encode(quad.p11)));
                uint first = uint(o.x) * R2_X + uint(o.y) * R2_Y;
                uint4 codes = quantize(v, threshold(first + uint4(0u, R2_X, R2_Y, R2_X + R2_Y)), out_luma);
                output_y[o] = codes.x;
                output_y[o + int2(1, 0)] = codes.y;
                output_y[o + int2(0, 1)] = codes.z;
                output_y[o + int2(1, 1)] = codes.w;
                right = 0.125 * (quad.p10 + quad.p11);
                own = 0.25 * (quad.p00 + quad.p01) + right;
            }
        }
        if (!edge) {
            // The output's chroma is left-sited: columns o.x - 1, o.x and o.x + 1 at 1/4, 1/2 and 1/4, in linear
            // light, of the quad's two rows.
            uint parity = (uint(step) & 1u) * THREADS;
            right_column[parity + thread] = right;
            GroupMemoryBarrierWithGroupSync();
            float3 left;
            if (place.x > 0u) {
                left = right_column[parity + thread - 1u];
            } else {
                uint row = 8u * place.y + 2u * uint(step);
                left = 0.125 * (edge_column[row] + edge_column[row + 1u]);
            }
            float3 rgb = encode(own + left);
            float y = dot(LUMA, rgb);
            float2 uv = float2((rgb.b - y) / (2.0 * (1.0 - 0.0722)), (rgb.r - y) / (2.0 * (1.0 - 0.2126)));
            uint2 sample = uint2(o) / 2u;
            uint2 at = sample * R2_X + sample.yx * R2_Y; // Cr takes the transposed sample
            if (inside) output_uv[sample] = quantize(uv.xyxy, threshold(at.xyxy), out_chroma).xy;
        }
    }
}
