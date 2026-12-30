package site.bftx.musik

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.drawable.BitmapDrawable
import coil.decode.DataSource
import coil.intercept.Interceptor
import coil.request.ImageResult
import coil.request.SuccessResult
import kotlin.math.PI
import kotlin.math.sin
import site.bftx.musik.data.Card
import site.bftx.musik.data.Explore
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Link
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Mood
import site.bftx.musik.data.Named
import site.bftx.musik.data.Page
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song
import site.bftx.musik.data.Translation
import site.bftx.musik.data.Word

/** Lagu, penyanyi, dan lirik karangan untuk potret. Tidak ada yang diambil dari lagu sungguhan. */
object Contoh {
    private fun cover(name: String) = "https://lh3.googleusercontent.com/$name=w120-h120-l90-rj"

    private fun song(id: Int, title: String, artist: String, album: String?, seconds: Int) = Song(
        id = "contoh$id",
        title = title,
        artists = artist.split(", ").map { Named(it, "UC$it") },
        album = album?.let { Named(it, "MPREb_$it") },
        duration = seconds,
        thumb = cover("lagu$id"),
        explicit = false,
    )

    val songs = listOf(
        song(1, "Pagi di Teras", "Senja Kala", "Rumah Kayu", 201),
        song(2, "Jalan Pulang", "Senja Kala", "Rumah Kayu", 243),
        song(
            3,
            "Catatan Panjang Tentang Hujan yang Turun Sepanjang Sore di Kota Kecil Tepi Laut Itu",
            "Orkes Lampu Jalan, Biduan Stasiun, Paduan Suara Kampung Seberang",
            "Rekaman Langsung dari Gedung Kesenian, Malam Kedua",
            4521,
        ),
        song(4, "Sebentar", "Rana", null, 61),
        song(5, "Lampu Kota", "Rana", "Malam Panjang", 188),
        song(6, "Titik Temu", "Dua Arah", "Persimpangan", 214),
        song(7, "Laut Tenang", "Dua Arah", "Persimpangan", 305),
        song(8, "Surat Kecil", "Mira Santika", "Surat-Surat", 176),
        song(9, "Menunggu Kereta", "Mira Santika", "Surat-Surat", 229),
        song(10, "Halaman Belakang", "Kebun Bunyi", "Musim Kemarau", 251),
    )

    private fun album(id: Int, title: String, artist: String, year: Int) =
        Link(Kind.ALBUM, "MPREb_$id", title, "Album \u2022 $artist \u2022 $year", cover("album$id"))

    val albums = listOf(
        album(1, "Rumah Kayu", "Senja Kala", 2021),
        album(2, "Malam Panjang", "Rana", 2023),
        album(3, "Persimpangan", "Dua Arah", 2019),
        album(4, "Surat-Surat", "Mira Santika", 2022),
        album(5, "Musim Kemarau", "Kebun Bunyi", 2020),
        album(6, "Rekaman Langsung dari Gedung Kesenian, Malam Kedua", "Orkes Lampu Jalan", 2018),
    )

    val artists = listOf("Senja Kala" to "1,2 jt", "Rana" to "860 rb", "Dua Arah" to "412 rb", "Mira Santika" to "2,4 jt")
        .mapIndexed { index, (name, count) ->
            Link(Kind.ARTIST, "UC$index", name, "$count pendengar bulanan", cover("penyanyi$index"))
        }

    val playlists = listOf("Sore di Teras" to 40, "Teman Kerja" to 62, "Jalan Jauh" to 55, "Hujan Bulan Desember" to 28)
        .mapIndexed { index, (name, count) ->
            Link(Kind.PLAYLIST, "VLPL$index", name, "Playlist \u2022 $count lagu", cover("playlist$index"))
        }

    /** Lagu [index] yang berupa video musik: gambarnya cuplikan video. */
    private fun video(index: Int) = songs[index].copy(id = "video$index", thumb = "https://i.ytimg.com/vi/karangan00$index/hqdefault.jpg")

    /** Rak lagu yang sebagian isinya video musik, seperti rak pertama di beranda internasional, dan rak video. */
    val mixed = listOf(
        Shelf("Lagu internasional", songs.mapIndexed { index, song -> Card.OfSong(if (index % 3 == 0) video(index) else song) }),
        Shelf("Video musik", (0 until 5).map { Card.OfSong(video(it)) }),
    )

    val shelves = listOf(
        Shelf("Album baru", albums.map { Card.OfLink(it) }),
        Shelf("Pilihan cepat", songs.map { Card.OfSong(it) }),
        Shelf("Penyanyi", artists.map { Card.OfLink(it) }),
        Shelf("Playlist pilihan", playlists.map { Card.OfLink(it) }),
    )

    /** Halaman Terkait, dengan susunan yang sama seperti dari YouTube Music: lagunya tanpa durasi. */
    val related = listOf(
        Shelf("Kamu mungkin juga suka", listOf(5, 6, 1, 0, 8, 7, 9, 2).map { Card.OfSong(songs[it].copy(duration = null)) }),
        Shelf("Penampilan lainnya", listOf(3, 0).map { Card.OfSong(video(it)) }),
        Shelf("Artis serupa", artists.map { Card.OfLink(it) }),
        Shelf("Rana", albums.drop(1).take(3).map { Card.OfLink(it) }),
        Shelf("Playlist yang direkomendasikan", playlists.map { Card.OfLink(it) }),
    )

    val albumPage = Page(
        Kind.ALBUM, "MPREb_1", "Rumah Kayu", "Album \u2022 Senja Kala \u2022 2021 \u2022 8 lagu, 31 menit", cover("album1"),
        songs.take(8), emptyList(),
    )
    val artistPage = Page(
        Kind.ARTIST, "UC0", "Senja Kala", "1,2 jt pendengar bulanan", cover("penyanyi0"),
        songs.take(5), listOf(Shelf("Album", albums.take(4).map { Card.OfLink(it) })),
    )

    val moods = listOf(
        "Bersemangat" to 0xFFFF8C28, "Santai" to 0xFF46A0DC, "Fokus" to 0xFF7878EB, "Olahraga" to 0xFFEB465A,
        "Pesta" to 0xFFDC50C8, "Perjalanan" to 0xFFF0BE3C, "Romantis" to 0xFFEB5A82, "Sedih" to 0xFF5A78B4,
        "Tidur" to 0xFF645AC8, "Akustik" to 0xFFAA8250, "Dangdut" to 0xFFF06E3C, "Hip hop" to 0xFFC8AA3C,
        "Indie dan alternatif" to 0xFF5AB482, "Jazz" to 0xFF5096AA, "Klasik" to 0xFFAAA08C, "Rock" to 0xFFC85032,
    ).map { (title, color) -> Mood(title, "p-$title", color) }

    val explore = Explore(
        moods,
        listOf(
            Shelf("Album dan singel baru", albums.map { Card.OfLink(it) }),
            Shelf("Tangga lagu", playlists.map { Card.OfLink(it) }),
        ),
    )

    private val words = listOf(
        10 to "Lampu kota menyala satu per satu",
        20 to "Aku menunggu di ujung jalan itu",
        30 to "",
        40 to "Angin sore membawa kabar baru",
        50 to "Langkah kita pelan menuju pulang",
        60 to "Esok pagi kita mulai lagi",
        70 to "Payung biru di dekat pintu",
        80 to "Kopi hangat menunggu di meja",
    )

    /** Baris yang mulai pada detik [second]. Tiap katanya dinyanyikan 700 milidetik. */
    private fun line(second: Int, text: String): LyricLine {
        val starts = text.indices.filter { text[it] != ' ' && (it == 0 || text[it - 1] == ' ') }
        val at = second * 1000L
        return LyricLine(at, text, starts.mapIndexed { index, from -> Word(at + index * 700L, from) }, (at + starts.size * 700L).takeIf { starts.isNotEmpty() })
    }

    val lyrics = Lyrics("synced", words.map { (second, text) -> line(second, text) }, "lrclib", null, foreign = true)

    /** Pengganti terjemahan dan bacaan Latin, supaya letak ketiga tulisannya terlihat. */
    val translation = Translation(
        "Contoh",
        words.map { (_, text) -> text.takeIf { it.isNotEmpty() }?.let { "Terjemahan untuk: ${it.lowercase()}" } },
    )
    val latin = words.map { (_, text) -> text.takeIf { it.isNotEmpty() }?.let { "bacaan ${it.lowercase().take(24)}" } }

    val plain = Lyrics("plain", words.map { (_, text) -> LyricLine(null, text) }, "youtube", "Sumber: Contoh")
}

/** Pemuat gambar yang melukis sampul karangan menurut nama gambarnya, tanpa jaringan. */
class SampulKarangan(private val context: Context) : Interceptor {
    private val painted = HashMap<String, Bitmap>()

    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val url = chain.request.data.toString()
        val picture = synchronized(painted) { painted.getOrPut(url) { paint(url) } }
        return SuccessResult(BitmapDrawable(context.resources, picture), chain.request, DataSource.MEMORY)
    }

    private fun paint(url: String): Bitmap {
        val name = url.substringBeforeLast('=')
        val side = Regex("""=w(\d+)""").find(url)?.groupValues?.get(1)?.toInt()?.coerceIn(32, 1024) ?: 256
        val seed = name.hashCode() and 0x7fffffff
        val palette = PALETTES[seed % PALETTES.size].map { it or (0xFF shl 24) }
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val s = side.toFloat()
        val brush = { color: Int -> Paint(Paint.ANTI_ALIAS_FLAG).also { it.color = color } }
        canvas.drawColor(palette[0])
        when (seed / 16 % 4) {
            0 -> {
                canvas.drawCircle(s * 0.62f, s * 0.36f, s * 0.2f, brush(palette[1]))
                for (step in 0..2) {
                    val wave = Path().apply {
                        moveTo(0f, s)
                        for (x in 0..32) {
                            val along = x / 32f
                            lineTo(along * s, s * (0.6f + step * 0.13f + 0.05f * sin(2 * PI * (along * 1.2 + step * 0.3)).toFloat()))
                        }
                        lineTo(s, s)
                        close()
                    }
                    canvas.drawPath(wave, brush(palette[1 + (step + 1) % 3]))
                }
            }
            1 -> for (step in 3 downTo 0) canvas.drawCircle(s * 0.3f, s * 0.7f, s * (0.17f + step * 0.17f), brush(palette[step % 4]))
            2 -> for (step in 0..4) {
                val top = s * (0.18f + step * 0.13f)
                canvas.drawRect(s * 0.16f, top, s * (0.84f - step * 0.11f), top + s * 0.07f, brush(palette[1 + step % 3]))
            }
            else -> {
                canvas.drawRect(s * 0.5f, 0f, s, s * 0.5f, brush(palette[1]))
                canvas.drawCircle(s * 0.25f, s * 0.75f, s * 0.2f, brush(palette[2]))
                canvas.drawRect(s * 0.6f, s * 0.6f, s * 0.9f, s * 0.9f, brush(palette[3]))
            }
        }
        return bitmap
    }

    private companion object {
        /** Latar, lalu tiga warna bentuk. */
        val PALETTES = listOf(
            listOf(0x0E3B43, 0xF2A541, 0xE4572E, 0xF3EFE0),
            listOf(0xF1E9DA, 0x2E294E, 0xD7263D, 0xF4A259),
            listOf(0x1B1B3A, 0xF49CBB, 0x7A5980, 0xF7D6E0),
            listOf(0x1F3A32, 0x8FC0A9, 0xE9D8A6, 0xC8553D),
            listOf(0xEE6C4D, 0x293241, 0xE0FBFC, 0x98C1D9),
            listOf(0xE9C46A, 0x264653, 0x2A9D8F, 0xF4F1DE),
            listOf(0x3D1E3F, 0xF4845F, 0xF7B267, 0xF25C54),
            listOf(0xA8DADC, 0x1D3557, 0xE63946, 0xF1FAEE),
            listOf(0x606C38, 0xFEFAE0, 0xBC6C25, 0xDDA15E),
            listOf(0x0B132B, 0x5BC0BE, 0x3A506B, 0xFFD166),
        )
    }
}
