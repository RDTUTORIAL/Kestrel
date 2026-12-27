# Kestrel – Alternatif PredatorSense untuk Linux

Dengan Kestrel, kamu bisa mengatur kipas CPU dan GPU, mode performa,
lampu RGB keyboard, logo, dan batas pengisian baterai pada laptop Acer
yang kompatibel. Aplikasi ini tersedia dalam bahasa Indonesia dan Inggris.

[English](../README.md) · [Unduh kode sumber rilis terbaru](https://github.com/RDTUTORIAL/Kestrel/releases/latest)

![Panel performa Kestrel dengan contoh suhu dan kecepatan kipas](images/performance-id.png)

## Cek laptop sebelum memasang

Baru **Acer Predator Helios Neo 16 PHN16-72 dengan Arch Linux** yang diuji
langsung. Pengujian Ubuntu, Debian, dan Fedora terbatas pada kontainer dan
kompilasi driver. Beberapa model Predator dan Nitro lama hanya mendukung
fitur eksperimental. Contohnya, Nitro AN515-57 hanya tercantum untuk RGB.

Jalankan perintah ini sebagai pengguna biasa. Pemeriksaan tidak mengubah
pengaturan laptop.

```sh
git clone https://github.com/RDTUTORIAL/Kestrel.git
cd Kestrel
./install.sh --lang id --list
./install.sh --lang id --check
```

Cocokkan kode model lengkap. Jika ada kendala, lihat [persyaratan per distro](compatibility.md#setup).
Setelah pemeriksaan berhasil, jalankan `./install.sh --lang id`.
Baca rencana pemasangan sebelum menyetujui. Instalasi penuh menggantikan
layanan profil daya desktop. Instalasi terbatas mempertahankan layanan itu.

## Mulai menggunakan Kestrel

Buka **Kestrel** dari menu aplikasi tanpa sudo, lalu pilih **ID** di bagian atas.

- **Kipas** langsung merespons perubahan. Mode Quiet dan Eco mengembalikan
  kendali kedua kipas ke firmware.
- **RGB keyboard** bisa diatur per zona dengan efek statis. Terapkan perubahan
  keyboard dan logo secara terpisah.
- **Profil** menyimpan mode performa, kipas, dan pencahayaan. Batas pengisian
  baterai berlaku untuk semua profil.

Panduan lanjutan dalam bahasa Inggris mencakup [perintah terminal](usage.md#command-line),
[dukungan eksperimental](compatibility.md#limited-installation), serta
[cara menghapus Kestrel dan memulihkan layanan daya](compatibility.md#deployment-and-recovery).

Kestrel adalah proyek independen yang tidak berafiliasi dengan Acer.
