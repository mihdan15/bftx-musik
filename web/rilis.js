// Tautan unduhan di halaman menunjuk ke rilis yang tertulis di index.html.
// Skrip ini menggantinya dengan rilis terbaru dari GitHub. Kalau GitHub tidak
// menjawab, tautan yang tertulis tetap berlaku.

const RILIS_TERBARU = "https://api.github.com/repos/mihdan15/bftx-musik/releases/latest";

const isiSemua = (nama, isi) => {
  for (const bagian of document.querySelectorAll(`[data-rilis="${nama}"]`)) isi(bagian);
};

const ukuran = (byte) =>
  `${(byte / 1048576).toLocaleString("id-ID", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;

const tanggal = (waktu) =>
  new Date(waktu).toLocaleDateString("id-ID", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "Asia/Jakarta",
  });

function pasang(rilis) {
  const versi = rilis.tag_name.replace(/^v/, "");
  isiSemua("versi", (bagian) => (bagian.textContent = versi));
  isiSemua("tanggal", (bagian) => (bagian.textContent = tanggal(rilis.published_at)));
  isiSemua("catatan", (bagian) => (bagian.href = rilis.html_url));

  for (const tautan of document.querySelectorAll("[data-berkas]")) {
    const berkas = rilis.assets.find((aset) => aset.name.endsWith(tautan.dataset.berkas));
    if (!berkas) continue;
    tautan.href = berkas.browser_download_url;
    const bagian = tautan.querySelector("[data-ukuran]");
    if (bagian) bagian.textContent = ukuran(berkas.size);
  }
}

// Di HP Android, tombol dan kartu Android yang pertama.
if (/Android/i.test(navigator.userAgent)) {
  const windows = document.getElementById("tombol-windows");
  const android = document.getElementById("tombol-android");
  windows.classList.remove("utama");
  android.classList.add("utama");
  document.getElementById("pilihan").prepend(android);
  const kartu = document.getElementById("kartu-android");
  kartu.parentElement.prepend(kartu);
}

fetch(RILIS_TERBARU, { headers: { Accept: "application/vnd.github+json" } })
  .then((jawaban) => (jawaban.ok ? jawaban.json() : Promise.reject(new Error(`GitHub menjawab ${jawaban.status}`))))
  .then(pasang)
  .catch((galat) => console.info("Tautan rilis bawaan dipakai:", galat.message));
