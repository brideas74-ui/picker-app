# Picker uygulaması (Windows, macOS, Linux)

Bu klasörü **ayrı ve herkese açık** bir GitHub deposuna koy (ör. `picker-app`).
Ana proje klasörünü koyma: Arduino kodlarında şifrelerin duruyor.

## Bir kez yapılacaklar
1. Güncelleme anahtarı üret (bu klasörde):

       npm install
       npm run tauri signer generate -- -w picker.key

2. GitHub deposu > Settings > Secrets and variables > Actions:
   - Secrets: `TAURI_SIGNING_PRIVATE_KEY` = `picker.key` içeriği, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` = anahtarın şifresi
   - Variables: `TAURI_PUBKEY` = `picker.key.pub` içeriği
3. `picker.key` dosyasını güvenli bir yerde sakla. Kaybedersen kurulu uygulamalar güncellenemez; çalınırsa başkası güncelleme imzalayabilir.
4. Netlify > Environment variables: `APP_REPO` = `kullaniciadin/picker-app`, siteyi yayınla.

## 2.0: uygulama artık kendi ekranlarıyla çalışır
- Arayüz uygulamanın içinde (`ui/`). AI cevapları, bilgisayar kontrolü ve mikrofon senin Groq anahtarınla doğrudan çalışır.
- Picker ile yerel ağdan konuşur (PickAI menüsü açık, aynı WiFi). ESP'ye yeni kodu yüklemen gerekir.
- Agent uygulamayla gelir, alttaki anahtardan açılıp kapanır. Bilgisayar kontrolü ve Picker bağlantısı için açık olmalıdır.
- Site ile 30 dakikada bir eşitlenir. Giriş, eşleştirme, dosyalar, paylaşım linkleri, kullanıcılar ve sayfa güncelleme yalnızca sen tıklayınca bağlanır.
- Evden uzaktayken uzaktan kontrol için siteyi kullan.
- WiFi ekleme şifresi yerel ağda şifrelenmeden gider; güvenmediğin ağda kullanma.
- Doğal ses yalnızca sitede; uygulama cihaz sesini kullanır.

## Sürüm çıkarmak
GitHub > Actions > release > Run workflow. Bitince sitedeki **Download** sayfası dosyaları kendisi bulur.
Yeni sürüm için `src-tauri/tauri.conf.json` içindeki `version` değerini artır ve tekrar çalıştır.
Kurulu uygulamalar açılışta yeni sürümü görür ve sorar. (Linux'ta otomatik güncelleme AppImage içindir.)

## Site adresin farklıysa
`src-tauri/src/main.rs` (SITE) ve `src-tauri/capabilities/default.json` (urls) içinde değiştir.

## İşletim sistemine göre
| | Windows | macOS | Linux (X11) |
|---|---|---|---|
| Site, panel, kütüphaneler | var | var | var |
| Uygulama/site açma, tuş, yazı yazma | var | var (Accessibility izni) | var |
| Ekran okuma | var | tesseract kurulu olmalı | tesseract kurulu olmalı |
| İsimle tıklama, ekranda numaralar | var | yok | yok |
| Mikrofon (uygulama içinde) | var | var | sistemin WebKit'ine bağlı, çalışmayabilir |

Uygulamalar ücretli sertifikayla imzalı değil. Windows: **Ek bilgi > Yine de çalıştır**.
macOS: Sistem Ayarları > Gizlilik ve Güvenlik > **Yine de aç**.
