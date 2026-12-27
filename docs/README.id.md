# Kestrel – Alternatif PredatorSense untuk Linux

Dengan Kestrel, kamu bisa mengatur kipas CPU dan GPU, mode performa,
lampu RGB keyboard, logo, dan batas pengisian baterai pada laptop Acer
yang kompatibel. Aplikasi ini tersedia dalam bahasa Indonesia dan Inggris.

[English](../README.md) · [Unduh rilis terbaru](https://github.com/RDTUTORIAL/Kestrel/releases/latest)

![Panel performa Kestrel dengan contoh suhu dan kecepatan kipas](images/performance-id.png)

## Cek laptop sebelum memasang

Baru **Acer Predator Helios Neo 16 PHN16-72 dengan Arch Linux** yang diuji
langsung. Pengujian Ubuntu, Debian, dan Fedora terbatas pada kontainer dan
kompilasi driver. Beberapa model Predator dan Nitro lama hanya mendukung
fitur eksperimental. Contohnya, Nitro AN515-57 hanya tercantum untuk RGB.

## Paket Arch Linux x86_64

Unduh [paket pacman v0.1.1](https://github.com/RDTUTORIAL/Kestrel/releases/download/v0.1.1/kestrel-acer-0.1.1-1-x86_64.pkg.tar.zst) dan
[checksum SHA-256](https://github.com/RDTUTORIAL/Kestrel/releases/download/v0.1.1/kestrel-acer-0.1.1-1-x86_64.pkg.tar.zst.sha256) ke folder yang sama.
Pasang header sesuai kernel, misalnya `linux-headers` atau `linux-lts-headers`.
Jika sebelumnya memasang dari kode sumber, [baca langkah migrasi](../packaging/aur/README.md#before-installing)
dulu. Jalankan perintah berikut di folder unduhan.

```sh
sha256sum -c kestrel-acer-0.1.1-1-x86_64.pkg.tar.zst.sha256 &&
  sudo pacman -U ./kestrel-acer-0.1.1-1-x86_64.pkg.tar.zst &&
  kestrel-acer-check
```

**Aktivasi dilakukan terpisah.** Ikuti [panduan aktivasi](../packaging/aur/README.md#check-support)
sesuai kode model dan fitur yang ditampilkan. Hanya akses penuh yang
menggantikan layanan profil daya desktop. Jalankan `kestrel-acer` atau pilih
**Kestrel** di menu aplikasi. Untuk memperbarui, unduh paket baru dari
GitHub Releases dan gunakan `pacman -U`. Untuk menghapus paket, ikuti
[panduan pemulihan](../packaging/aur/README.md#recovery-and-removal).

## Instalasi dari kode sumber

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
