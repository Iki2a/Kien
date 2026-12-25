// Full-precision inverse projection, evaluated once per logical viewport.
cbuffer View : register(b0) { float2 extent; float height; float padding; };
RWTexture2D<float4> field : register(u0);
[numthreads(8, 8, 1)]
void project(uint3 pixel : SV_DispatchThreadID) {
    if (any(pixel.xy >= extent)) return;
    precise float2 p = (float2(pixel.xy) + 0.5 - extent * 0.5) / height;
    precise float2 q = p * float2(1.25, 2.0);
    precise float r = 0.55 * (q.x * q.x + q.y * q.y);
    field[pixel.xy] = float4(0.5 + p * r * 0.5, 0, 1);
}
