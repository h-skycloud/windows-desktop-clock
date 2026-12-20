<div align="center">

<img src="assets/showcase/banner.png" alt="Windows için Masaüstü Saati — Tanıtım Bannerı" width="100%" />

<br />

<h1>Windows için Masaüstü Saati</h1>

<p>
  <strong>Windows 11 için Rust ve yerel Win32 API’leriyle yazılmış ultra hafif masaüstü saati.</strong><br />
  Keskin Space Mono tipografi, Windows 11 Fluent arayüz, canlı sayaçlar ve günlük alarmlar — minimum RAM ve işlemci yüküyle.
</p>

<p>
  <img src="https://img.shields.io/badge/Windows-11%20%2F%2010-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 11 / 10" />
  <img src="https://img.shields.io/badge/Rust-Yerel%20Win32-F74C00?style=for-the-badge&logo=rust&logoColor=white" alt="Rust Yerel Win32" />
  <img src="https://img.shields.io/badge/Kaynak%20T%C3%BCketimi-~3%20MB%20RAM%20%C2%B7%20%250%20Bo%C5%9Fta%20CPU-4CD99B?style=for-the-badge&labelColor=14171C" alt="Düşük RAM ve CPU" />
  <img src="https://img.shields.io/badge/S%C3%BCr%C3%BCm-1.4.0-1C2028?style=for-the-badge&labelColor=14171C" alt="Sürüm 1.4.0" />
</p>

<p>
  <a href="README.md">English</a> &nbsp;·&nbsp; <strong>Türkçe</strong>
</p>

</div>

---

## Neden Masaüstü Saati?

Modern masaüstü araçlarının çoğu yalnızca saati göstermek için tarayıcı motoru (Electron / WebView2) çalıştırıp 150–400 MB RAM tüketir. **Masaüstü Saati**, hiçbir harici arayüz çatısı olmadan doğrudan yerel **Rust + Win32 GDI** üzerine inşa edilmiştir:

| Mimari Tercih | Kazanç |
| :--- | :--- |
| **Saf Yerel Win32 + GDI** | Tek hafif `.exe` dosyası, anında açılış, boşta ~3 MB RAM tüketimi. |
| **Birleştirilmiş Zamanlayıcı (`SetCoalescableTimer`)** | Varsayılan olarak dakikada bir (saniye veya sayaç açıkken saniyede bir) uyanır — **boşta ~%0 CPU**. |
| **Önbellekli Yüzey ve Yazı Tipi Havuzu** | DIB yüzeyleri ve `HFONT` tutamaçları kareler arasında yeniden kullanılarak saniye başı GDI bellek hareketi ortadan kaldırılır. |
| **İsteğe Bağlı Sistem DLL Yükleme** | `dwmapi.dll` ve `comdlg32.dll` yalnızca menü/ayarlar açıldığında dinamik yüklenip serbest bırakılır. |
| **Kapalıyken Sıfır Arayüz Yükü** | Sağ tık Fluent menüsü, Ayarlar penceresi ve giriş pencereleri kapandığında tüm GDI kaynaklarını anında serbest bırakır. |

---

## Yenilenmiş Windows 11 Fluent Arayüz

<div align="center">
  <img src="assets/showcase/ui-showcase.png" alt="Yenilenmiş Fluent Ayarlar Penceresi ve Sağ Tık Menüsü" width="100%" />
</div>

- **Otomatik Koyu / Açık Tema Uyumu** — Windows tema tercihini otomatik algılar; DWM üzerinden yerel Windows 11 yuvarlatılmış köşeler ve koyu/açık başlık çubuğu uygular.
- **Fluent Sağ Tık Menüsü** — Tek tıkla `%0 · %25 · %50 · %75 · %100` saydamlık çubuğu, saniye anahtarı, canlı kronometre/geri sayım durum göstergeleri ve temiz alt menüler.
- **Titreşimsiz Ayarlar Penceresi** — Çift tamponlu (double-buffered) GDI çizimi, fare üstüne gelme efektleri, sürüklenebilir saydamlık kaydırıcıları, tek tıkla hazır stiller (**Minimal Mint**, **Obsidian Glass**, **Warm Amber**, **Pure White**) ve **Koyu / Açık / Izgara** canlı önizleme arka plan seçici.

---

## Stiller, Sayaçlar ve Çoklu Monitör Yerleşimi

<div align="center">
  <img src="assets/showcase/features-bento.png" alt="Saat Stilleri, Sayaçlar, Günlük Alarmlar ve Çoklu Monitör Haritası" width="100%" />
</div>

### Hızlı Başlangıç

`MasaustuSaati.exe` dosyasını çalıştır. Saat varsayılan olarak ana ekranın üst ortasında açılır:

- **Taşıma:** Saati sürükleyerek ekranlar arasında istediğin yere konumlandır.
- **Menü:** Fluent sağ tık menüsünü açmak için saate sağ tıkla. Arka plan **%100 saydamken** menüyü açmak için herhangi bir rakama sağ tıkla.
- **Tek tıkla sayaç:** Saatin altındaki **Stopwatch** veya **Countdown** paneline tıklayarak sayacı başlat, duraklat veya sürdür.

### Seçenekler (Options)

- **General** — Windows oturumu açıldığında otomatik başlatmayı ve saniye gösterimini açıp kapat (kapalıyken dakikada bir, açıkken saniyede bir güncellenir).
- **Appearance** — Tek tıkla hazır temaları uygula ya da yazı tipini, saat/dakika/saniye boyutlarını (`14–96 px`) ayrı ayrı, rakam ve arka plan renklerini ve saydamlık oranını (`%0–100`) özelleştir. Koyu, Açık veya Izgara zemin üzerinde anlık önizle.
- **Position** — Bağlı monitörleri gerçek Windows dizilimi, görev çubuğu alanı ve merkez kılavuzlarıyla gör. Saati harita üzerinde sürükle, hizalama seç, kenara tam yaslamak için boşluğu `0 px` yap veya çift doğrusal (bilinear) yumuşatmalı döndürme (`-180°..180°`) ve `0° / 45° / 90°` kısayollarını kullan.
- **Timers & Alarms** — Kronometre ve geri sayım panellerinin görünürlüğünü, yazı tipini, renklerini ve saydamlık kaydırıcısını ayrı ayrı düzenle; geri sayım süresini (`SS:DD:ss`) belirle ve 12 adede kadar günlük alarm (`SS:DD`) yönet.

> Panel stilleri, geri sayım süresi ve alarmlar `%LOCALAPPDATA%\MasaustuSaati\settings.txt` konumunda saklanır. Açık sayaçların ilerlemesi uygulama yeniden açıldığında sıfırdan başlar.

---

## Kaynaktan Derleme

Windows üzerinde [Rust](https://www.rust-lang.org/tools/install) ve **Microsoft C++ Build Tools** kurulu olduktan sonra:

```powershell
cargo build --locked --release
```

Çalıştırılabilir dosya `target\release\MasaustuSaati.exe` konumunda oluşturulur.

---

## Lisans ve Atıf

Uygulamaya gömülü gelen **Space Mono Bold** yazı tipi [SIL Open Font License 1.1](assets/Space-Mono-LICENSE.txt) kapsamındadır.
