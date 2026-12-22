// Penggambar isi jendela: segitiga berwarna dan bergambar dari egui.
//
// Setelah berkas ini diubah, jalankan
// `cargo test -p bftx-musik-app --lib -- --ignored write_the_shaders` untuk
// memperbarui sudut.bin dan piksel.bin. Yang masuk ke aplikasi hanya kedua
// berkas itu, supaya penyusun HLSL tidak perlu dimuat saat jendelanya dibuka.

cbuffer Window : register(b0) {
    // Ukuran jendela dalam titik egui.
    float2 size;
    float2 unused;
};

struct Corner {
    float2 at : POSITION;
    float2 uv : TEXCOORD0;
    float4 color : COLOR0;
};

struct Pixel {
    float4 at : SV_POSITION;
    float2 uv : TEXCOORD0;
    float4 color : COLOR0;
};

Texture2D picture : register(t0);
SamplerState sampling : register(s0);

Pixel corner(Corner corner) {
    Pixel pixel;
    pixel.at = float4(2.0 * corner.at.x / size.x - 1.0, 1.0 - 2.0 * corner.at.y / size.y, 0.0, 1.0);
    pixel.uv = corner.uv;
    pixel.color = corner.color;
    return pixel;
}

// Warna egui sudah dikalikan kepekatannya dan dipadukan apa adanya, tanpa
// diubah ke ruang warna linear.
float4 pixel(Pixel pixel) : SV_TARGET {
    float4 color = pixel.color * picture.Sample(sampling, pixel.uv);
    // Derau kurang dari satu tingkat warna, supaya peralihan warna yang halus
    // tidak terlihat bergaris. Rumusnya interleaved gradient noise (Jimenez
    // 2014).
    float noise = frac(52.9829189 * frac(dot(pixel.at.xy, float2(0.06711056, 0.00583715))));
    color.rgb += (noise - 0.5) * 0.95 / 255.0;
    return color;
}
