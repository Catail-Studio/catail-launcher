# Catail Launcher

Catail Studio'nun bütün uygulamalarını tek pencereden kurmak, açmak, güncellemek ve kaldırmak için küçük bir Windows aracı.
Hiçbir zaman zorunlu değildir: her uygulama kendi başına indirilip kurulabilir ve Launcher olmadan eksiksiz çalışır.

- Ücretsiz ve açık kaynak (MIT). Hesap yok, telemetri yok.
- Catail'in kedi temaları ve pati imleçleri; istersen Catail-SS'in kedisini ve dilini kendiliğinden kullanır.

## Ne yapar

- Her uygulama için bir kart: harf işareti, yüklü sürüm, yeni sürüm, açık mı.
- **Aç · Yükle · Güncelle · Kaldır**, ayrıca **Hepsini kur** ve **Hepsini güncelle**.
- Uygulama hangi yoldan kurulmuş olursa olsun (site, GitHub, Launcher) görülür: Windows'un kaldırma listesinden ve
  `%LOCALAPPDATA%\Catail Studio\bridge\` köprü klasöründen.
- Launcher'ın kendi yeni sürümü çıkınca üstte bir şerit belirir; tek tıkla güncellenip yeniden açılır.

## Güvenlik

İndirilen hiçbir şey doğrulanmadan kullanılmaz:

- **Uygulama listesi** sitede durur (`https://catailstudio.com/apps.json` + `apps.json.sig`) ve stüdyonun güncelleme anahtarıyla
  imzalıdır. İmzası tutmayan liste yok sayılır; Launcher içindeki kopyayı kullanır.
- **Kurulum dosyaları** GitHub sürümlerinden indirilir ve kurulmadan önce yanlarındaki `.sig` ile (Catail-SS'in kendi
  güncelleyicisiyle aynı anahtar) ya da imzalı listedeki SHA-256 ile doğrulanır. İkisi de yoksa kurulmaz.
- Kurulumlar kullanıcı klasörüne, sessiz (`/S`) yapılır; yönetici izni istemez.

## İki kanal: site ve Microsoft Store

Store kuralları (Store Policies 10.1.5) gereği Store'daki bir uygulama, yayımcısının diğer uygulamalarını ancak Store üzerinden
kurdurabilir. Bu yüzden aynı kod iki biçimde derlenir:

| | Site/GitHub sürümü | Store sürümü (`--features store`) |
|---|---|---|
| Kurma | GitHub'dan indirir, doğrular, sessiz kurar | Uygulamanın Store sayfasını açar |
| Güncelleme | Kendisi yapar | Store yapar |
| Kaldırma | Uygulamanın kaldırıcısını sessiz çalıştırır | Windows'un Uygulamalar sayfasını açar |

Store sürümünde indirme ve kurma kodu hiç derlenmez. Bir uygulamanın Store ürün kimliği belli olunca `apps.json` içindeki
`storeId` alanına yazılır.

## Uygulama listesi (`apps.json`)

Asıl kopya web sitesinin deposunda: `web site/public/apps.json`. Bir uygulama eklenince ya da değişince:

1. `web site/public/apps.json` dosyasını düzenle, `updated` tarihini yükselt.
2. Web sitesi klasöründe `npm run apps` (dosyayı stüdyonun anahtarıyla imzalar, `apps.json.sig` yazar).
3. Siteyi yayımla. Launcher'ın içindeki kopyayı da (`src-tauri/apps.json`) aynı dosyayla güncelle; bir sonraki sürümde
   internetsiz açılışta da yeni liste görünür.

Her uygulamanın alanları: `id`, `name`, `mark` (harf işareti), `bridge` (köprüdeki adı), `repo`, `installer` (sürüm yerine `*`),
`uninstallKey` (Windows kaldırma listesindeki anahtar), `exe`, `storeId`, `page`, `tagline`, `sha256` (imzasız yayımlanmış
kurulum dosyaları için, dosya adına göre). Launcher'ın kendi kaydında `"self": true` vardır; kart olarak gösterilmez.

## Sürüm çıkarmak

1. `package.json`, `src-tauri/Cargo.toml` ve `src-tauri/tauri.conf.json` içindeki sürümü yükselt, commit et, `vX.Y.Z` etiketini gönder.
2. GitHub Actions (`.github/workflows/release.yml`) testleri çalıştırır, kurulum dosyasını derler ve yayımlar.
3. **İmza:** depoda (ya da bir kez organizasyonda) `TAURI_SIGNING_PRIVATE_KEY` secret'ı stüdyonun güncelleme anahtarının
   içeriğiyle tanımlıysa kurulum dosyasının `.sig` dosyası da çıkar. Bu olmadan Launcher kendi güncellemesini doğrulayamaz.

Yerelde imzalı derleme:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\catail.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
npx tauri build --config src-tauri/tauri.signing.conf.json
```

Store sürümü: `npx tauri build -- --features store`.

## Geliştirme

```powershell
npm install
npm run tauri dev        # uygulamayı geliştirme modunda açar
npm test                 # arayüz testleri (vitest)
cd src-tauri
cargo test               # Rust testleri
cargo test -- --ignored  # internete ve bu bilgisayardaki kurulumlara bakan testler
cargo clippy --all-targets -- -D warnings
```

`npm run dev` tarayıcıda da açılır; Tauri yokken komutlar `src/lib/devMocks.ts` ile örnek yanıt verir
(`?store` Store sürümünü, `?offline` bağlantısız hali, `?self` Launcher güncellemesini gösterir).

## Yapı

```
src-tauri/src/
  lib.rs        Tauri kurulumu
  commands.rs   Pencerenin çağırdığı komutlar, durum
  catalog.rs    Uygulama listesi: içerideki kopya, sitedeki imzalı kopya
  releases.rs   GitHub'da en yeni kurulum dosyası
  install.rs    İndirme, doğrulama, sessiz kurma ve kaldırma (Store sürümünde yok)
  verify.rs     minisign imzası ve SHA-256
  detect.rs     Yüklü uygulamalar: kaldırma listesi + köprü
  bridge.rs     Stüdyonun uygulamaları arasındaki yerel köprü (diğer depolarla aynı dosya)
src/
  App.tsx, components/   Kartlar, tema paneli, onay penceresi
  lib/                   ipc, kart durumu, ayarlar
  i18n/                  tr.json, en.json
  assets/                Catail'den: tema, kediler, pati imleçleri, logolar
```

Uygulama simgesi geçici ("L" harfi); asıl logo hazır olunca `npx tauri icon` ile değişir.

## Lisans

MIT. Bkz. [LICENSE](LICENSE).
