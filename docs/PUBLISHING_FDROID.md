# Notava — F-Droid & IzzyOnDroid Yayın Rehberi

Notava, F-Droid politikalarına tam uyumlu **`foss`** derleme varyantı (`io.github.halildnm.notava`) ile gelir:
- Sıfır Google Play Services (`com.google.android.gms`)
- Sıfır uygulama içi APK güncelleyici (`REQUEST_INSTALL_PACKAGES` yok)
- Sıfır kapalı kaynaklı font/ikon (Apple SF Pro ve SF Symbols tamamen kaldırıldı)
- Sıfır önceden derlenmiş `.so` / `.aar` / `.onnx` ikili dosyası (`fossProdRelease` içinde)
- `dependenciesInfo { includeInApk = false; includeInBundle = false }` aktif
- `fastlane/metadata/android/{en-US,tr-TR}/` hazır (`512×512` ikon, `1024×500` feature graphic, açıklamalar ve changelog)

---

## 1. İmzalı GitHub Sürümü için Keystore Ayarı (Tek Seferlik)

GitHub Releases ve IzzyOnDroid üzerinde kendi imzaladığın APK'ların otomatik yayımlanması için **Settings → Secrets and variables → Actions** altına şu 4 sırrı ekle:
- `KEYSTORE_BASE64` (`.jks` dosyanın base64 içeriği)
- `KEYSTORE_PASSWORD`
- `KEY_ALIAS`
- `KEY_PASSWORD`

> Bu sırlar olmadan da CI tamamen yeşil çalışır ve F-Droid'in kendi sunucularında yaptığı gibi imzasız `fossProdRelease` derleyip FOSS hijyen taramasını doğrular.

---

## 2. Hızlı Yayın: IzzyOnDroid (1–3 Gün)

IzzyOnDroid, F-Droid istemcilerinde (F-Droid, Droid-ify, Neo Store) doğrudan kullanılabilen en büyük ikinci açık kaynak Android deposudur.

1. GitHub'da imzalı `NotavaFOSS-v1.0.0.apk` ve `NotavaFOSS-v1.0.0_arm64-v8a.apk` dosyalarını içeren `v1.0.0` sürümünü yayımla.
2. [IzzyOnDroid Inclusion Request](https://gitlab.com/IzzyOnDroid/repo/-/issues/new?issuable_template=Inclusion_Request) sayfasında yeni kayıt aç:
   - **Repo:** `https://github.com/halildnm/Notava`
   - **Package ID:** `io.github.halildnm.notava`
   - **License:** `GPL-3.0-only`
   - **APK Asset Pattern:** `NotavaFOSS-v[0-9.]+\.apk` (evrensel) veya `NotavaFOSS-v[0-9.]+_arm64-v8a\.apk`
   - **Fastlane:** `fastlane/metadata/android/` (otomatik algılanır)

---

## 3. Ana Hedef: F-Droid Resmi Deposu (`fdroiddata`)

1. [gitlab.com/fdroid/fdroiddata](https://gitlab.com/fdroid/fdroiddata) deposunu fork'la.
2. [`docs/fdroid-metadata-template.yml`](fdroid-metadata-template.yml) dosyasını `metadata/io.github.halildnm.notava.yml` olarak kopyala.
3. GitLab'da yeni bir Merge Request aç (etiket: `new-app`).
4. F-Droid'in otomatik CI boru hattı `fossProdRelease` derlemesini sıfırdan kaynak koddan inşa eder, `fdroid scanner` taramasından geçirir ve onay sonrası F-Droid ana deposunda yayımlar.
5. `fastlane/metadata/android/{en-US,tr-TR}/images/phoneScreenshots/` altına telefonundan 3–5 ekran görüntüsü eklemen mağaza sayfasını çok güçlendirir.
