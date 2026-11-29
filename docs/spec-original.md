# Proje: GTA V (Legacy) Tek Tık Mod Yükleyici — "GTAForge"

Sen bu projenin baş geliştiricisisin. Aşağıdaki gereksinimlere göre Windows için bir masaüstü uygulaması geliştireceksin. **Kod yazmaya başlamadan önce** bu dokümanı okuyup bana kısa bir uygulama planı (klasör yapısı, crate/NuGet listesi, ilk milestone'un görev listesi) sun ve onayımı bekle. Onaydan sonra milestone milestone ilerle; her milestone sonunda çalışan, test edilmiş bir durum bırak ve commit at.

---

## 1. Amaç

GTA V'e mod kurmak (özellikle add-on araba) tek mod için ~10 dakika sürüyor ve modlar farklı formatlarda geliyor. Bu uygulama:

- Kullanıcının indirdiği mod arşivlerini (zip / 7z / rar) veya klasörlerini **toplu olarak** alır,
- Her modun **türünü ve formatını otomatik tespit eder**,
- Kurulumdan **önce** bir rapor (çakışmalar, uyarılar, yapılacak değişiklikler) gösterir,
- Onaydan sonra hepsini **otomatik olarak** oyuna entegre eder (dlc.rpf paketleme, dlclist.xml düzenleme vb.),
- Gerekli **add-on limit kaldırma** ayarlarını yapar,
- Kullanıcının **mod paketleri** oluşturup paylaşmasına ve tek tıkla kurmasına izin verir,
- Her kurulumu **geri alınabilir** yapar (yedek + kaldırma).

Hedef: 100 arabanın manuel ~3 saatlik kurulumunu ~10 dakikaya indirmek.

## 2. Kapsam Sınırları

- **Sadece GTA V Legacy (PC)** desteklenecek. Enhanced sürümü şimdilik kapsam dışı; ama mimari ileride eklenebilecek şekilde soyutlanmalı (`GameEdition` enum'u, edition'a özel path/format katmanı).
- Steam, Epic Games ve Rockstar Launcher kurulumlarını destekle.
- Uygulama **sadece hikâye modu** içindir. Online'a yönelik hiçbir özellik olmayacak.
- OpenIV'yi **GUI otomasyonuyla kontrol etmeyeceğiz** (OpenIV'nin otomasyon API'si yok). OpenIV'den sadece kullanıcının kurmuş olması beklenen `mods` klasörü yönlendirmesini (`OpenIV.asi` + ASI loader) kullanıyoruz. Tüm RPF okuma/yazma işlerini uygulama kendisi yapar.

## 3. Mimari

```
┌──────────────────────────────────────────┐
│  Frontend: React + TypeScript + Vite     │  UI, rapor ekranı, ilerleme, ayarlar
│  (Tailwind + shadcn/ui, i18n: tr / en)   │
└──────────────┬───────────────────────────┘
               │ Tauri commands + events
┌──────────────▼───────────────────────────┐
│  Core: Rust (Tauri 2, src-tauri)         │  Orkestrasyon, arşiv açma, tespit motoru,
│                                          │  meta parse, çakışma analizi, kurulum
│                                          │  planı, transaction/rollback, SQLite kayıt
└──────────────┬───────────────────────────┘
               │ JSON-Lines over stdin/stdout (sidecar process)
┌──────────────▼───────────────────────────┐
│  RpfEngine: C# .NET 8 console (sidecar)  │  RPF7 okuma/yazma, dlc.rpf üretme,
│  CodeWalker.Core kullanır                │  update.rpf içindeki dosyaları düzenleme
└──────────────────────────────────────────┘
```

### 3.1 Repo yapısı (öneri, gerekirse iyileştir)

```
/apps/desktop/            → Tauri app (React frontend + src-tauri Rust)
/crates/gtaforge-core/    → Saf Rust kütüphane (Tauri'ye bağımlı değil, test edilebilir)
/engine/RpfEngine/        → C# .NET 8 console app (sidecar)
/engine/RpfEngine.Tests/  → xUnit testleri
/fixtures/                → Testler için SENTETİK örnek mod yapıları (gerçek telifli mod dosyası koyma)
/docs/                    → Mimari notlar, protokol şeması, mod format dokümanları
```

### 3.2 RpfEngine (C# sidecar)

- .NET 8, `dotnet publish -r win-x64 --self-contained -p:PublishSingleFile=true` ile tek exe; Tauri'ye `externalBin` sidecar olarak paketlenir.
- RPF işlemleri için **CodeWalker.Core** kullan (dexyfex/CodeWalker). Lisansını kontrol et, gereken atıf/lisans dosyalarını projeye ekle ve uygulamanın "Hakkında" ekranında göster.
- **Şifreleme anahtarları uygulamayla dağıtılmayacak.** CodeWalker'ın yaptığı gibi kullanıcının kendi `GTA5.exe` dosyasından çalışma anında çıkarılacak ve kullanıcının AppData'sında cache'lenecek.
- Protokol: Her satır bir JSON mesajı. İstek: `{ "id": "...", "cmd": "...", "args": { ... } }`. Yanıt: `{ "id": "...", "ok": true, "result": {...} }` veya `{ "id": "...", "ok": false, "error": { "code": "...", "message": "..." } }`. Uzun işlemler için `{ "id": "...", "progress": 0.42, "message": "..." }` event'leri.
- Minimum komut seti (gerekirse genişlet):
  - `init { gamePath }` → anahtarları yükle/çıkar, oyun build sürümünü döndür
  - `rpf.list { rpfPath, innerPath? }`
  - `rpf.extract { rpfPath, innerPath, outPath }`
  - `rpf.readText { rpfPath, innerPath }` / `rpf.writeText { rpfPath, innerPath, content }`
  - `rpf.replaceFile { rpfPath, innerPath, sourcePath }`
  - `rpf.create { outPath, sourceDir, encryption }` → klasör ağacından (iç içe rpf'ler dahil) yeni RPF üret
  - `dlc.build { outDir, spec }` → gevşek dosyalardan tam bir add-on `dlc.rpf` üret (content.xml + setup2.xml + data/ + x64/... )
  - `dlclist.add { updateRpfPath, dlcName }` / `dlclist.remove { ... }` / `dlclist.list { ... }`
- Rust tarafında bu protokol için tip güvenli bir client yaz (`serde` ile request/response tipleri, timeout, process crash'te yeniden başlatma).

### 3.3 Rust Core sorumlulukları

- **Oyun tespiti:** Registry + Steam `libraryfolders.vdf` + Epic manifest'leri + Rockstar Launcher kayıtları. `GTA5.exe` dosya sürümünden build numarasını oku. Legacy değilse net bir hata ver.
- **Ön koşul kontrolü (Doctor ekranı):** `dinput8.dll` / ASI loader, `OpenIV.asi`, `mods/` klasörü, `mods/update/update.rpf` var mı? Yoksa `mods/update/update.rpf`'yi orijinalden kopyalayarak hazırla (kullanıcı onayıyla). ScriptHookV / ScriptHookVDotNet gereken modlar için bunların varlığını ve oyun build'iyle uyumunu kontrol et.
- **Arşiv açma:** zip, 7z, rar. Arşivler **güvenilmez veri**dir: zip-slip / path traversal koruması, maksimum boyut ve dosya sayısı limiti, iç içe arşiv derinlik limiti. Mod içindeki exe/script'ler **asla çalıştırılmaz**.
- **Tespit motoru** (bkz. Bölüm 4).
- **Meta parse:** `vehicles.meta`, `carvariations.meta`, `carcols.meta`, `handling.meta`, `vehiclelayouts.meta`, `dlctext.meta`, `content.xml`, `setup2.xml` — `quick-xml` ile. Bozuk/eksik XML'leri tolere et ve uyarı üret.
- **Çakışma analizi** (bkz. Bölüm 5).
- **Kurulum planı → transaction:** Her kurulum bir `InstallPlan` (adım listesi) üretir; uygulanmadan önce UI'da gösterilir. Uygulanırken journal tutulur; hata olursa otomatik rollback.
- **Kayıt veritabanı:** AppData'da SQLite (`rusqlite`): kurulu modlar, hangi dosyaları eklediği/değiştirdiği, yedeklerin yeri, hash'ler. Kaldırma bu kayıttan yapılır.

## 4. Mod Türleri ve Tespit Motoru

Tespit motorunu **genişletilebilir** tasarla: her mod türü için bir handler.

```rust
trait ModHandler {
    fn id(&self) -> &'static str;
    fn detect(&self, tree: &ModTree) -> Option<Detection>;   // güven skoru + gerekçe
    fn analyze(&self, d: &Detection, ctx: &GameContext) -> Analysis; // conflicts, warnings, requirements
    fn plan(&self, a: &Analysis, ctx: &GameContext) -> Vec<InstallStep>;
}
```

Desteklenecek türler (öncelik sırasıyla, milestone'lara bölünmüş):

1. **Add-on araç — hazır `dlc.rpf`** (klasörde `dlc.rpf` var). → `mods/update/x64/dlcpacks/<dlcname>/dlc.rpf` + dlclist kaydı.
2. **Add-on araç — gevşek dosyalar** (`.yft`, `_hi.yft`, `.ytd`, `+hi.ytd` + meta dosyaları). → `dlc.build` ile sıfırdan dlc.rpf üret.
3. **Replace araç** (mevcut bir aracın yerine geçen yft/ytd). → `mods/` altındaki ilgili rpf'te dosya değiştir, orijinali yedekle.
4. **Add-on ped**, **add-on silah** (add-on dlc mantığı).
5. **Script modları:** `.asi` (oyun köküne), ScriptHookVDotNet `.dll` / `.cs` / `.vb` (`scripts/` klasörüne), LUA vb. Gereksinimleri (ScriptHookV, SHVDN) rapora yaz.
6. **Map modları** (`.ymap`, `.ytyp` içeren dlc'ler) ve **genel dosya değiştirme modları** (texture/ses/grafik).
7. **OpenIV paketleri (`.oiv`):** `assembly.xml`'i parse edip kendi InstallPlan'ımıza çevir (OpenIV'yi çalıştırmadan).
8. **Tanınmayan modlar:** "Bilinmiyor" olarak işaretle, dosya ağacını göster, kullanıcının elle eşleme yapmasına izin ver. Asla tahminle kurma.

Her tespit bir **güven skoru** ve **gerekçe** taşır ("dlc.rpf bulundu", "vehicles.meta içinde 3 modelName bulundu" gibi). Düşük güvenli tespitler raporda sarı ile işaretlenir.

Readme dosyalarını (`readme.txt`, `install.txt`) okuyup kullanıcıya raporda göster ama kurulum kararını readme'ye göre **otomatik değiştirme**.

## 5. Kurulum Öncesi Rapor

Kullanıcı modları sürükleyip bıraktıktan sonra, tek bir dosyaya dokunmadan önce rapor ekranı gelir:

- Mod listesi: tür, isim, dlc adı, araç isimleri (modelName / gameName), boyut, güven skoru.
- **Çakışmalar:**
  - aynı `modelName` / `txdName` / `handlingId`,
  - aynı dlc klasör adı,
  - `carcols.meta` içindeki çakışan `modkit` ID'leri, `sirenSettings` / `lightSettings` ID'leri,
  - zaten kurulu bir modla çakışma,
  - aynı dosyayı değiştiren iki replace modu.
  Her çakışma için çözüm önerisi sun (atla / yeniden adlandır / ID'yi yeniden ata / üzerine yaz). Otomatik yeniden adlandırma/ID atama, ilgili tüm meta referanslarını tutarlı şekilde güncellemeli.
- **Uyarılar:** eksik meta, bozuk XML, eksik `_hi` LOD dosyası, gereken ama kurulu olmayan bağımlılıklar (ScriptHookV vb.), oyun build uyumsuzluğu.
- **Limit durumu:** Bu kurulumdan sonra toplam add-on sayısı ve limit ayarlarının yeterli olup olmadığı (bkz. Bölüm 6).
- **Yapılacak değişikliklerin tam listesi** (hangi dosya eklenecek/değiştirilecek), tahmini süre ve disk alanı.
- Rapor JSON/HTML olarak dışa aktarılabilir olsun.

## 6. Add-on Limit Kaldırma

Belli sayıda add-on'dan sonra oyun çöker ya da araçlar yüklenmez. Uygulama bunu otomatik ele almalı:

- `mods/update/update.rpf/common/data/gameconfig.xml`: oyun build sürümüne **uygun** bir gameconfig uygula (pool limitleri yükseltilmiş). Build'e uymayan gameconfig oyunu çökertir, bu yüzden build ↔ gameconfig eşlemesini veri dosyası olarak tut ve uyumsuzsa uygulama.
- **Heap Adjuster** ve **Packfile Limit Adjuster** gibi ASI eklentilerinin varlığını kontrol et; yoksa kullanıcıyı bilgilendir. Bunlar üçüncü parti araçlar: lisanslarını kontrol etmeden uygulamaya **gömme**; dağıtıma izin vermiyorlarsa kullanıcıyı resmi indirme sayfasına yönlendir ve indirdiği dosyayı uygulamanın kurmasını sağla.
- Add-on sayısına göre önerilen ayar seviyesini hesapla ve raporda göster.
- Tüm bu değişiklikler de diğer kurulumlar gibi yedeklenir ve geri alınabilir.

## 7. Mod Paketleri

- Kendi paket formatımız: `.gfpack` (zip) + kökte `manifest.json`:
  ```json
  {
    "formatVersion": 1,
    "name": "JDM Paketi",
    "author": "...",
    "description": "...",
    "gameEdition": "legacy",
    "minGameBuild": 0,
    "mods": [
      { "id": "...", "path": "mods/supra-a80/", "handler": "addon-vehicle-loose", "dlcName": "supraa80", "sha256": "..." }
    ],
    "settings": { "applyLimitAdjustments": true }
  }
  ```
- Kullanıcı kurulu/analiz edilmiş modları seçip paket oluşturabilir. Paketi kurarken aynı tespit + rapor + transaction akışı çalışır.
- Paket içi bütünlük kontrolü (sha256). Paket formatı versiyonlansın.

## 8. Güvenlik, Yedekleme ve Geri Alma

- **İlk çalıştırmada** ve her kurulumdan önce, değişecek dosyaların yedeğini al (özellikle `mods/update/update.rpf`). Yedekler AppData altında, hash'leriyle.
- Mod bazında **kaldır**, ayrıca **son kurulumu geri al** ve **her şeyi temiz duruma döndür** seçenekleri.
- **Asla orijinal oyun dosyalarına dokunma**; tüm değişiklikler `mods/` klasörü veya oyun köküne eklenen ASI/script dosyalarıyla sınırlı. Orijinal dosyayı değiştirmesi gereken bir mod tipi çıkarsa dur ve bana sor.
- Oyun çalışıyorsa (process kontrolü) kurulum başlatma.
- Disk alanı kontrolü.
- **Uygulama içi hatırlatmalar** (UI'da kalıcı ve görünür olmalı):
  - "Modlar sadece hikâye modu içindir; modlu oyunla GTA Online'a girmek ban riski taşır."
  - "Kurulumdan önce yedek alınır; sorun olursa Ayarlar → Geri Al'dan geri dönebilirsin."
  - Oyun güncellendiğinde (build değiştiğinde) ScriptHookV / gameconfig uyumsuzluğu uyarısı.

## 9. UI / UX

- Ekranlar: **Kurulum (sürükle-bırak)** → **Rapor** → **İlerleme** → **Sonuç**; ayrıca **Kurulu Modlar**, **Paketler**, **Doctor / Ön Koşullar**, **Ayarlar**, **Hakkında / Lisanslar**.
- Türkçe ve İngilizce (i18n altyapısı baştan kurulsun, varsayılan Türkçe).
- Koyu tema öncelikli, modern ve sade arayüz.
- Uzun işlemlerde gerçek ilerleme (mod bazında + toplam), iptal edilebilir (iptal = güvenli rollback).
- Log ekranı + log dosyası (AppData), "hata raporu oluştur" butonu (kişisel path'leri maskeleyerek).

## 10. Performans Hedefi

- 100 add-on araçlık bir partinin (orta boy modlar) analiz + kurulumu, ortalama bir SSD'de **~10 dakikanın altında** tamamlanmalı.
- Arşiv açma ve meta parse işlemleri paralel (`rayon` / `tokio`); RPF yazma sidecar tarafında sıralı ama toplu (batch) yapılmalı. dlclist/update.rpf düzenlemeleri tüm parti için **tek seferde** yazılmalı, mod başına ayrı ayrı değil.

## 11. Teknik Tercihler

- Rust: stable, `tauri 2`, `serde`, `quick-xml`, `zip`, 7z ve rar için uygun crate'ler (lisanslarını kontrol et; RAR için lisans kısıtlarını belgele), `rusqlite`, `thiserror`/`anyhow`, `tracing`, `rayon`/`tokio`, `sha2`.
- C#: .NET 8, CodeWalker.Core, xUnit.
- Frontend: React 18+, TypeScript strict, Vite, Tailwind, shadcn/ui, TanStack Query (gerekirse), Zustand ya da benzeri hafif state.
- Lint/format: `clippy` (warnings = error), `rustfmt`, `dotnet format`, ESLint + Prettier.
- CI (GitHub Actions, windows-latest): build + test + lint; release'te imzasız installer (MSI/NSIS) üret.

## 12. Test Stratejisi

- `/fixtures` altında **sentetik** mod yapıları üret (gerçek telifli mod dosyası kullanma): hazır-dlc, gevşek dosyalı, replace, bozuk XML, çakışan modelName, iç içe arşiv, zip-slip saldırısı içeren arşiv vb.
- Rust: tespit motoru, meta parse, çakışma analizi, InstallPlan üretimi, rollback için unit + integration testler. Sidecar'ı mock'layan testler.
- C#: RPF oluştur → oku → içerik doğrula round-trip testleri; dlclist ekle/çıkar testleri.
- Gerçek oyunla uçtan uca test bende (Windows, Legacy) yapılacak: her milestone sonunda bana adım adım bir **manuel test listesi** ver.

## 13. Milestone'lar

1. **M0 — İskelet:** Monorepo, Tauri + React çalışır, C# sidecar paketlenir ve `ping` komutuna yanıt verir, CI yeşil.
2. **M1 — Oyun tespiti + Doctor:** Legacy kurulum tespiti, build okuma, ön koşul kontrolleri, `mods/` hazırlığı, anahtar çıkarma (`init`).
3. **M2 — Hazır dlc.rpf add-on araçlar:** Arşiv açma, tespit, rapor (temel), kurulum, dlclist, SQLite kayıt, kaldırma, rollback.
4. **M3 — Gevşek dosyalı add-on araçlar:** `dlc.build`, meta parse, çakışma analizi + otomatik çözüm, tam rapor ekranı.
5. **M4 — Limit kaldırma:** gameconfig eşleme, adjuster kontrolleri, limit hesaplayıcı.
6. **M5 — Replace araçlar + script modları + `.oiv` desteği.**
7. **M6 — Mod paketleri (`.gfpack`) oluşturma/kurma.**
8. **M7 — Ped/silah/map/genel modlar, cilalama, i18n tamamlama, installer.**

Her milestone için: kabul kriterlerini yaz, testleri ekle, `docs/` altındaki ilgili dokümanı güncelle, commit at.

## 14. Çalışma Kuralları

- Belirsiz bir GTA V dosya formatı/davranışı ile karşılaşırsan **tahminle kod yazma**; varsayımını açıkça belirt, `docs/assumptions.md` dosyasına kaydet ve bana sor.
- Kullanıcının oyun dosyalarını bozabilecek her işlem, önce yedek + journal mekanizmasından geçmeli; bu kuralı atlayan bir kod yolu olmamalı.
- Gizli anahtar, telifli mod dosyası veya üçüncü parti binary'leri repoya ekleme.
- Geliştirme ortamında GTA V yoksa, oyuna bağımlı kısımları soyutla (`GameFs` trait'i) ve testleri sahte bir oyun klasörüyle çalıştır.

**İlk adım:** Bu dokümanı özetle, gördüğün riskleri/eksikleri listele, M0 ve M1 için detaylı görev listesini çıkar ve onayımı bekle.
