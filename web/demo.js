// Tombol Putar demo di atas gambar pembuka. Videonya baru diunduh sesudah
// tombolnya ditekan, dan sesudah selesai gambarnya kembali.

const film = document.getElementById("film");
const tombol = document.getElementById("putar-demo");

tombol.hidden = false;
tombol.addEventListener("click", () => {
  tombol.hidden = true;
  film.hidden = false;
  film.focus();
  film.play();
});

film.addEventListener("ended", () => {
  const dipakai = document.activeElement === film;
  film.hidden = true;
  film.currentTime = 0;
  tombol.hidden = false;
  if (dipakai) tombol.focus({ preventScroll: true });
});
