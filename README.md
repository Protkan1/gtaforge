# GTAForge

**Türkçe** · [English](#english)

GTAForge, **GTA V Legacy (PC)** için bir mod kurucusudur. Mod arşivlerini
(araçlar, scriptler, haritalar, grafik modları ve daha fazlası) içine
bırakırsın; GTAForge her modun türünü tanır, hiçbir şeyi değiştirmeden önce
bir rapor gösterir (çakışmalar, uyarılar, yapılacak değişiklikler), onaydan
sonra hepsini tek seferde kurar. Her değişiklik geri alınabilir; oyunun
orijinal dosyalarına dokunulmaz.

> ⚠️ **Yalnızca hikâye modu içindir. Modlu oyunla GTA Online'a girme;
> hesabın yasaklanabilir.** GTAForge, Rockstar Games veya Take-Two
> Interactive ile bağlantılı değildir.

### Kurulum

1. [Releases](https://github.com/Protkan1/gtaforge/releases) sayfasından
   en son `GTAForge_..._x64-setup.exe` dosyasını indir.
2. Çalıştır. Kurulum dosyası henüz imzalı olmadığı için Windows
   "Windows kişisel bilgisayarınızı korudu" diyebilir:
   **Ek bilgi → Yine de çalıştır**.
3. GTAForge'u aç ve aşağıdaki ilk kurulumu yap.

### İlk kurulum

GTAForge ilk açılışta bu adımları sırayla gösterir; sonradan **Doctor →
İlk kurulum adımları** ile yeniden açabilirsin.

1. **Oyun:** GTA V Legacy klasörünü kendisi bulur; bulamazsa klasörü seç.
2. **Kontrol:** Doctor eksik Windows bileşenlerini (Visual C++, .NET
   Framework 4.8) ve sorunlu dosyaları söyler.
3. **LML:** resmî sayfasından indir, zip'i açmadan pencereye bırak.
4. **gameconfig:** **İndir** düğmesine bas. Bu olmadan add-on araçlar oyunu
   yükleme ekranında kapatır.
5. **ASI yükleyici, Heap Adjuster, Packfile Limit Adjuster:** ekrandaki
   düğmelerle kur.
6. **Script modları için:** Script Hook V zip'ini de aynı şekilde bırak;
   ScriptHookVDotNet'i Doctor'daki bağımlılıklar listesinden indir.

Sonra mod arşivlerini **Kurulum** sayfasına bırak. Dosyaları oyun klasörüne
elle kopyalama; GTAForge doğru yere koyar ve geri alabilir.

### Bilinen sorunlar

Bunlar modların kendisinden ya da oyunun 3889 sürümünden gelir. GTAForge
kurulumdan önce raporda uyarır; karar senindir.

- **Superman V2:** oyun bazen açılmıyor, bazen oynarken kapanıyor. Ek eşya
  paketi de yükleme sırasında oyunu kapatıyor.
- **Improved Spider-Man:** maskesiz (Unmasked) kostümler oyunu yüklemede
  donduruyor ya da kapatıyor. Diğer kostümler etkilenmiyor.
- **Liberty City V Remix:** 3889'da çalışmıyor; yükleme ekranında kalabilir.
- **LSPDFR ile JulioNIB modları (Thor, Superman):** birlikte çalışmıyor,
  göreve çıkarken oyun donuyor. Birini Garaj'dan kapat.
- **RAGE Plugin Hook ve ELS:** ELS araçlarının ışıkları yanmıyor. RAGE Plugin
  Hook açıkken Menyoo'nun model adı kutusu ve LSPDFR'ın polis bilgisayarı (Q)
  oyunu dondurabiliyor.
- **GTAO Diamond Casino in SP 3.2:** oyun açılışta siyah ekranda kalıyor.

GTAForge erken test aşamasındadır. Tüm liste:
[`data/known-issues.json`](data/known-issues.json) ve
[`docs/release-blockers.md`](docs/release-blockers.md).

### Lisans

Copyright (C) 2026 GTAForge contributors. GTAForge özgür yazılımdır; yalnızca
**GNU GPL sürüm 3** koşullarıyla (`GPL-3.0-only`) dağıtılır: [`LICENSE`](LICENSE).
Hiçbir garanti verilmez. İçindeki üçüncü parti bileşenler:
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

---

## English

GTAForge is a mod installer for **GTA V Legacy (PC)**. Drop mod archives in
(vehicles, scripts, maps, graphics mods and more); GTAForge detects each
mod's type, shows a report before it changes anything (conflicts, warnings,
planned changes), and installs everything in one batch after you confirm.
Every change can be undone; original game files are never modified.

> ⚠️ **Story mode only. Do not join GTA Online with a modded game; your
> account may be banned.** GTAForge is not affiliated with Rockstar Games or
> Take-Two Interactive.

### Install

1. Download the latest `GTAForge_..._x64-setup.exe` from
   [Releases](https://github.com/Protkan1/gtaforge/releases).
2. Run it. The installer is not signed yet, so Windows may show "Windows
   protected your PC": **More info → Run anyway**.
3. Open GTAForge and do the first-time setup below.

### First-time setup

GTAForge shows these steps on its first start; open them again with
**Doctor → First-time setup steps**.

1. **Game:** it finds the GTA V Legacy folder itself; if not, choose it.
2. **Check:** the Doctor names missing Windows components (Visual C++, .NET
   Framework 4.8) and problem files.
3. **LML:** download it from its official page and drop the zip, unopened,
   on the window.
4. **gameconfig:** press **Download**. Without it, add-on cars close the
   game on the loading screen.
5. **ASI loader, Heap Adjuster, Packfile Limit Adjuster:** install them with
   the buttons on the screen.
6. **For script mods:** drop the Script Hook V zip the same way, and
   download ScriptHookVDotNet from the Doctor's dependency list.

Then drop mod archives on the **Install** page. Do not copy files into the
game folder by hand; GTAForge puts them in the right place and can undo it.

### Known issues

These come from the mods themselves or from game version 3889. GTAForge warns
in the report before anything is installed; the choice is yours.

- **Superman V2:** the game sometimes does not start and sometimes closes
  while you play. Its extra props package closes the game while it loads.
- **Improved Spider-Man:** the Unmasked outfits freeze or close the game while
  it loads. The other outfits are not affected.
- **Liberty City V Remix:** does not work on 3889; the game may stay on the
  loading screen.
- **LSPDFR with JulioNIB's mods (Thor, Superman):** do not work together, the
  game freezes when going on duty. Switch one of them off in the Garage.
- **RAGE Plugin Hook and ELS:** ELS cars show no lights. While RAGE Plugin
  Hook runs, Menyoo's model name box and LSPDFR's police computer (Q) can
  freeze the game.
- **GTAO Diamond Casino in SP 3.2:** the game stays on a black screen while it
  starts.

GTAForge is in early testing. The full list:
[`data/known-issues.json`](data/known-issues.json) and
[`docs/release-blockers.md`](docs/release-blockers.md).

### License

Copyright (C) 2026 GTAForge contributors. GTAForge is free software under the
**GNU GPL version 3** only (`GPL-3.0-only`): [`LICENSE`](LICENSE). It comes
with no warranty. Bundled third-party components:
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

### For developers

| Path | What it holds |
|---|---|
| `apps/desktop/` | Tauri 2 app: React + TypeScript UI (`src/`) and a thin Rust shell (`src-tauri/`) |
| `crates/gtaforge-core/` | All app logic, as a plain Rust library with no Tauri dependency |
| `crates/gtaforge-rpf/` | RPF7 archive library written clean-room from public format docs |
| `data/` | Our own data files, embedded at compile time |
| `fixtures/` | Synthetic test data only |
| `docs/` | Architecture, assumptions, licensing, milestone notes |

Setup: [docs/dev-setup.md](docs/dev-setup.md).

```powershell
cd apps/desktop
npm ci
npx tauri dev
```
