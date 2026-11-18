struct Input { float4 rect : RECT; float4 uv : TEXCOORD; float4 color : COLOR; };
struct Pixel { float4 position : SV_Position; float2 uv : TEXCOORD; float4 color : COLOR; };
Pixel vs(Input i, uint id : SV_VertexID) {
    float2 corner = float2(id & 1, (id >> 1) & 1);
    Pixel o;
    o.position = float4(lerp(i.rect.xy, i.rect.zw, corner), 0, 1);
    o.uv = lerp(i.uv.xy, i.uv.zw, corner);
    o.color = i.color;
    return o;
}
struct VertexInput { float4 rect : RECT; float4 uv : TEXCOORD; float4 color : COLOR; float2 corner : CORNER; };
// Keep the original lerps on the GPU: precomputing endpoints on the CPU could round differently.
Pixel vs_warp(VertexInput i) {
    Pixel o;
    o.position = float4(lerp(i.rect.xy, i.rect.zw, i.corner), 0, 1);
    o.uv = lerp(i.uv.xy, i.uv.zw, i.corner);
    o.color = i.color;
    return o;
}
Texture2D atlas : register(t0);
Texture2D colors : register(t1);
SamplerState nearestSampler : register(s0);
float4 ps(Pixel i) : SV_Target {
    if (i.color.a < 0) return colors.Sample(nearestSampler, i.uv);
    float coverage = atlas.Sample(nearestSampler, i.uv).r;
    return i.color * coverage;
}
