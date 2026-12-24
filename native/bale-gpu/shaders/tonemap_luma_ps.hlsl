#include "tonemap_common.hlsli"
// Pass 1, the only one that reads the source: each output pixel once. Its luma goes straight to the output's plane, from
// the exact value; the value itself goes to the intermediate the chroma pass mixes. Two builds: the area average of a
// downscale, and the tone-mapped pixel itself when the output is as large as the source (BALE_ONE_TO_ONE).
struct Targets {
    float luma : SV_Target0;
    float4 value : SV_Target1;
};
Targets main(float4 position : SV_Position) {
    uint2 p = uint2(position.xy);
    float3 light = output_linear(int2(p));
    float3 encoded = encode_output(light);
    Targets t;
    // params.z: 0 = NV12 (8-bit UNORM views, ordered-dithered: Bayer, or R2 in the BALE_DITHER_R2 build),
    // 1 = P010 (10-bit code in the high bits of R16_UNORM, plainly rounded).
    t.luma = params.z > 0.5 ? quantize_luma10(encoded.x)*64.0/65535.0
                            : quantize_luma8(encoded.x, p)/255.0;
    t.value = float4(legacy_math() ? encoded : light, 0.0);
    return t;
}
