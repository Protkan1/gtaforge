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
3. GTAForge'u aç; oyunu kendisi bulur. **Bağımlılıklar** sayfasından
   eksikleri gör. Script Hook V ve LML'yi resmî sayfalarından indirip
   zip'leri açmadan **Kurulum** sayfasına bırak; gameconfig'i ise
   Bağımlılıklar sayfasındaki **İndir** düğmesiyle GTAForge kurar. Mod arşivlerini de
   Kurulum sayfasına bırakabilirsin. Araç modları için LML ve gameconfig
   gereklidir.

Şu an erken test aşamasındadır; bilinen sorunlar:
[`data/known-issues.json`](data/known-issues.json) ve
[`docs/release-blockers.md`](docs/release-blockers.md).

### Lisans

Yakında (GPL-3.0 planlanıyor).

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
3. Open GTAForge; it finds the game itself. The **Dependencies** page
   shows what is missing. Download Script Hook V and LML from their
   official pages and drop the zips, unopened, on the **Install** page;
   GTAForge installs the gameconfig with the **Download** button on the
   Dependencies page. Mod archives go to the Install page too. Car mods need
   LML and the gameconfig.

This is an early test build; known issues:
[`data/known-issues.json`](data/known-issues.json) and
[`docs/release-blockers.md`](docs/release-blockers.md).

### License

Coming soon (GPL-3.0 planned).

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
