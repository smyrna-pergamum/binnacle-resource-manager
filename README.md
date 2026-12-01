<p align="center"><img src="public/binnacle.svg" width="112" alt="Binnacle"></p>

<h1 align="center">BINNACLE</h1>
<p align="center"><b>System &amp; AI Resource Control Center</b><br>Windows · Linux · macOS — Tauri 2 + Rust + vanilla JS</p>
<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License"></a>
  <a href="https://github.com/smyrna-pergamum/binnacle-resource-manager/actions/workflows/build.yml"><img src="https://github.com/smyrna-pergamum/binnacle-resource-manager/actions/workflows/build.yml/badge.svg" alt="build"></a>
  <a href="https://github.com/smyrna-pergamum/binnacle-resource-manager/releases/latest"><img src="https://img.shields.io/github/v/release/smyrna-pergamum/binnacle-resource-manager?label=download" alt="latest release"></a>
</p>

> **Binnacle**, gemilerde pusulanın ve seyir göstergelerinin durduğu dikmedir; kaptan geminin durumunu tek bakışta oradan okur.
> Bu uygulama da işletim sisteminin tüm kaynaklarını — CPU, bellek, disk, ağ, GPU ve **yerel AI servisleri** — tek merkezden izler, analiz eder ve yönetir.

Binnacle bir Task Manager klonu değildir: izleme + analiz (Bottleneck Hunter, Memory Leak Hunter, Resource Prediction, Process DNA) + kontrollü yönetim (öncelik, affinity, askıya alma, otomasyon kuralları, Resource Optimizer) + AI altyapısı gözlemi bir arada.

**İlke:** İşletim sisteminin vermediği hiçbir değer uydurulmaz. Desteklenmeyen metrik `N/A` olarak gösterilir. Tarayıcı önizleme modunda tüm değerler simülasyondur ve bu, ekranda sürekli bir bantla belirtilir.

---

## İndir

Hazır kurulum dosyaları **[Releases → en son sürüm](https://github.com/smyrna-pergamum/binnacle-resource-manager/releases/latest)** sayfasındadır:

| Platform | Dosya |
|---|---|
| Windows 10/11 (x64) | `Binnacle_<sürüm>_x64-setup.exe` (önerilen) veya `.msi` |
| Debian / Ubuntu | `.deb` — `sudo apt install ./Binnacle_<sürüm>_amd64.deb` |
| Fedora / RHEL / openSUSE | `.rpm` — `sudo dnf install ./Binnacle-<sürüm>-1.x86_64.rpm` |
| Tüm Linux dağıtımları | `.AppImage` — `chmod +x` ve çalıştır |
| macOS Apple Silicon | `Binnacle_<sürüm>_aarch64.dmg` |
| macOS Intel | `Binnacle_<sürüm>_x64.dmg` |

> **İmzasız derlemeler:** Dosyalar kod imzalı / notarize değildir. Windows SmartScreen'de **Ek bilgi → Yine de çalıştır**; macOS'ta uygulamaya sağ tık → **Aç** (veya `xattr -dr com.apple.quarantine /Applications/Binnacle.app`).

Sürümler `v*` etiketiyle GitHub Actions'ta otomatik derlenir ve tüm platformlar başarılı olunca yayımlanır.

## Ekran görüntüleri

| | |
|---|---|
| ![Linux native dashboard](docs/screenshots/linux-native-dashboard.png) | ![Linux native AI](docs/screenshots/linux-native-ai.png) |
| ![Dashboard dark](docs/screenshots/preview-dashboard-dark.png) | ![Diagnostics](docs/screenshots/preview-diagnostics.png) |
| ![Process Explorer](docs/screenshots/preview-processes.png) | |

*Üst satır: Linux üzerinde native uygulama (gerçek telemetri; AI endpoint'leri test sunucusu). Alt satırlar: tarayıcı önizleme modu (simülasyon).*

---

## Modüller

| Grup | Ekran | İçerik |
|---|---|---|
| MONITOR | **Dashboard** | KPI'lar + sparkline, performans zaman çizelgesi, sağlık skoru, top process, AI runtime ve disk özeti |
| | **CPU Intelligence** | Canlı çekirdek ısı haritası (kullanım + frekans), 2 dk çekirdek geçmişi, load average / PSI, top tüketiciler |
| | **Memory Intelligence** | Bellek haritası, cache/commit/kernel pool/wired/compressed, swap geçmişi, **Memory Leak Hunter** |
| | **Storage & I/O** | Volume kapasitesi, volume başına okuma/yazma, aralık seçmeli geçmiş, I/O yapan süreçler |
| | **Network Intelligence** | Arayüzler, IP/MAC/MTU, hata sayaçları, geçmiş, sahibi belli **soket tablosu** |
| | **GPU & Accelerators** | NVIDIA (NVML), AMD (Linux sysfs), Apple GPU; sıcaklık, güç, saat, P-state, encoder/decoder, **VRAM haritası** |
| AI | **AI Systems** | Ollama, llama.cpp, LM Studio, vLLM + her OpenAI-uyumlu servis; model envanteri, **VRAM'de kalma oranı / CPU offload**, tok/s, KV cache, runtime başına CPU/RAM/VRAM, model boşaltma |
| CONTROL | **Process Explorer** | Süreç ağacı (alt ağaç toplamlı), thread listesi, Process DNA, öncelik, affinity, suspend/resume, terminate/kill |
| | **Resource Allocation** | İş yükü grupları (AI / tarayıcı / geliştirme / sistem), **Workload Balancer** planları (AI focus, çekirdek bölme, geri alma) |
| | **Power & Thermal** | Sensörler, termal geçmiş, pil sağlığı, güç profilleri (powercfg / power-profiles-daemon / pmset) |
| | **Automation Engine** | Auto-Healing kuralları: koşul + süre → eylem; dry-run, cooldown, korumalı süreç listesi |
| INSIGHT | **System Diagnostics** | **Bottleneck Hunter**, **Resource Prediction**, **Resource Optimizer**, **System Stress Lab** |
| | **System Integrity** | Masquerading (System32 dışı sistem binary'si), beklenmeyen parent, temp/download'dan çalışan veya diskte olmayan binary, süreç patlaması, ağa açık AI portları |
| | **Events & Telemetry** | Resource Timeline (1 saat / 1 sn), denetim kaydı, CSV / JSON dışa aktarma |

### Öne çıkan özellikler

| Özellik | Nasıl çalışır |
|---|---|
| Resource Prediction | Son 10 dk'lık RAM / swap / VRAM ve volume doluluğu üzerinde doğrusal regresyon → tükenme süresi + R² güveni |
| Bottleneck Hunter | Doygun CPU, tek thread darboğazı, bellek baskısı, aktif swap, PSI I/O stall, dolu volume, VRAM dolu, termal, **modelin kısmen CPU'da çalışması**, sızıntı |
| Process DNA | 5 sn örneklerle süreç profili: ortalama/tepe CPU, burstiness (σ/μ), bellek eğimi, I/O → "CPU-bound", "Bursty", "Memory-growing", "AI runtime"… |
| Memory Leak Hunter | Süreç başına RSS regresyonu: ≥ 2 dk, eğim ≥ eşik, R² ≥ eşik, %60+ monoton artış → RAM'in ne zaman biteceği |
| Smart Allocation / Workload Balancer | Önizlemeli öncelik ve affinity planları, oturum içinde geri alma |
| Auto-Healing | Kural motoru: bildirim, öncelik düşürme, working set kırpma, Ollama modelini boşaltma, (hedefli) sonlandırma |
| System Stress Lab | Sınırlı CPU (FP) ve bellek bant genişliği testleri: ≤ 120 sn, ≤ kullanılabilir RAM'in %50'si |

---

## Mimari

```
┌──────────────────────── Binnacle UI (WebView) ────────────────────────┐
│ Dashboard · CPU · Memory · Storage · Network · GPU · AI · Processes … │
└───────────────▲─────────────── Tauri IPC (invoke + events) ───────────┘
                │  "telemetry" (her örnekte) · "ai-status" · "automation"
┌───────────────┴──────────── Resource Management Service (Rust) ───────┐
│ sampler      tek uzun ömürlü thread, delta-doğru CPU/I/O, 1 sa geçmiş │
│ analytics    leak hunter · bottleneck · prediction · process DNA      │
│ optimizer    açıklanabilir öneriler, PID yeniden doğrulama            │
│ automation   kural motoru (dry-run, cooldown, protected list)         │
│ integrity    DFIR tarzı triage                                        │
│ ai           connector'lar: Ollama · llama.cpp · LM Studio · vLLM ·   │
│              OpenAI-uyumlu (yalnızca loopback, aksi açıkça izinli)    │
│ gpu          NVML (dinamik yükleme) · amdgpu sysfs · IOAccelerator    │
│ platform/    windows.rs · linux.rs · macos.rs  ← OS soyutlama katmanı │
└───────────────▲───────────────────────────────────────────────────────┘
                │ Win32 / ntdll / PSAPI · /proc /sys PSI sched_* · sysctl proc_pidinfo
┌───────────────┴───────────────────────────────────────────────────────┐
│ Kernel: scheduler · memory manager · storage · network · power        │
└───────────────────────────────────────────────────────────────────────┘
```

**AI servisleri gömülü değildir.** Binnacle yalnızca bilgisayarda zaten çalışan servislere bağlanır. Yeni bir motor eklemek için: `src-tauri/src/ai.rs` içinde `AiKind`'a bir varyant ve bir `probe_*` fonksiyonu eklemek yeterli. OpenAI REST dilini konuşan her motor (`/v1/models`) ek kod olmadan **OpenAI-compatible** olarak çalışır. Ayarlar → *Manage endpoints* ekranından endpoint eklenir; *Discover* varsayılan portları tarar (11434, 8080, 1234, 8000, 5001, 1337).

### Kendi işletim sisteminle entegrasyon

Kendi kernel'ın metrikleri IPC veya bir sistem API'si üzerinden sunduğunda, Binnacle'a yeni bir backend eklemen yeterli:

1. `src-tauri/src/platform/` altına `myos.rs` ekle (Windows tabanlı bir OS için `windows.rs`'i kopyalamak iyi bir başlangıç).
2. Aynı fonksiyon kümesini uygula: `mem_extras`, `pressure`, `thread_counts`, `threads`, `set_priority`, `set_affinity`, `suspend/resume/terminate`, `connections`, `power_info`, `relaunch_elevated`…
3. Kernel'ın henüz sunmadığı her şey için `None` veya `Err("Unsupported …")` döndür. UI bunları otomatik olarak `N/A` gösterir, sahte değer üretilmez.
4. `platform/mod.rs` içinde `cfg` ile seç.

UI ile backend arasındaki sözleşme `src-tauri/src/model.rs` dosyasıdır (`Snapshot`, `ProcSnap`, `GpuSnap`…).

---

## Platform desteği

| Yetenek | Windows | Linux | macOS |
|---|---|---|---|
| Çekirdek başına kullanım + frekans | ✅ | ✅ | ✅ |
| Load average / PSI | — | ✅ / ✅ | ✅ / — |
| Bellek detayı | commit, cache, kernel paged/non-paged, handle | meminfo (cache, dirty, slab, commit, hugepages) | vm_stat (wired, compressed, active) + memory pressure |
| Thread listesi | ✅ ToolHelp + CPU süresi | ✅ /proc task + son çalıştığı CPU | ⏳ (task_for_pid yetkisi gerekir) |
| Öncelik | priority class | nice | nice |
| CPU affinity | ✅ (ilk 64 CPU) | ✅ | ❌ (XNU desteklemez) |
| Suspend / resume | NtSuspendProcess | SIGSTOP / SIGCONT | SIGSTOP / SIGCONT |
| Working set kırpma | ✅ | — | — |
| GPU | NVIDIA (NVML) | NVIDIA (NVML) + AMD (sysfs) | Apple GPU (IOAccelerator) |
| Süreç başına VRAM | ✅ (WDDM'de sürücü vermeyebilir) | ✅ | — |
| Soket tablosu + PID | netstat -ano | /proc/net + fd eşleme | lsof |
| Güç profilleri | powercfg | power-profiles-daemon | pmset Low Power Mode |
| Yetki yükseltme | **UAC ile yeniden başlatma** | işlem başına **pkexec** | işlem başına **yönetici istemi** |
| Sensörler | sürücüye bağlı (WMI) | hwmon | SMC |
| Pil | ✅ | ✅ | ✅ |

---

## Derleme

Ön koşullar: **Node.js 20+**, **Rust stable** ve Tauri 2 sistem bağımlılıkları.

| OS | Ek gereksinimler |
|---|---|
| Windows 10/11 | Visual Studio Build Tools (MSVC + Windows SDK), WebView2 (Win11'de hazır) |
| Linux | `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev build-essential pkg-config` (Fedora / Arch eşdeğerleri) — `policykit-1` (pkexec) önerilir |
| macOS 11+ | Xcode Command Line Tools (`xcode-select --install`) |

```bash
npm install
npm run tauri dev        # geliştirme (canlı yenileme)
npm run tauri build      # dağıtım paketi
```

Çıktılar `src-tauri/target/release/bundle/` altında:

- **Windows:** NSIS `.exe` kurulum + `.msi`
- **Linux:** `.deb`, `.rpm`, `.AppImage`
- **macOS:** `.app` + `.dmg`

Her platform kendi üzerinde derlenir.

### CI ve sürüm yayımlama

[`.github/workflows/build.yml`](.github/workflows/build.yml):

1. **test** — Linux, macOS ve Windows'ta `npm run build`, `cargo clippy -D warnings` ve `cargo test --lib`.
2. **bundle** — Windows x64, Linux x64, macOS Apple Silicon ve macOS Intel paketleri; her push'ta Actions artifact'ı olarak saklanır.
3. **release** — `v*` etiketi itildiğinde önce taslak release açılır, dört platformun dosyaları yüklenir, hepsi başarılıysa release yayımlanır. Sürüm notları: [`.github/release-notes.md`](.github/release-notes.md).

Yeni sürüm çıkarmak için `package.json`, `src-tauri/Cargo.toml` ve `src-tauri/tauri.conf.json` içindeki sürümü yükseltip etiketi it:

```bash
git tag v0.2.1 && git push origin v0.2.1
```

**Sadece arayüz:** `npm run dev` ile tarayıcıda simülasyon modunda açılır (sistem eylemleri devre dışıdır). Arayüz 480 px genişliğe kadar duyarlıdır: dar pencerede kenar çubuğu ikon şeridine döner, ızgaralar alt alta dizilir, tablolar kendi içinde kayar.

**Headless test:** `binnacle --selftest` toplayıcıyı ve bütün analizleri arayüz olmadan çalıştırır ve bir JSON rapor yazar. CI, hata raporu ve yeni platform portları için kullanılabilir (`binnacle.exe --selftest > report.json`).

```bash
cd src-tauri && cargo test --lib    # regresyon, leak hunter, URL politikası, süreç kontrolleri
```

---

## Güvenlik modeli

- Uygulama varsayılan olarak **normal kullanıcı** yetkisiyle çalışır. Yükseltme yalnızca gerektiğinde istenir: Windows'ta UAC ile yeniden başlatma, Linux'ta pkexec, macOS'ta yönetici istemi. Yükseltilmiş komutlar yalnızca doğrulanmış tamsayılar ve sabit token'larla kurulur; serbest metin kabul edilmez.
- PID 0/4/1 ve Binnacle'ın kendisi hiçbir zaman hedef alınmaz. **Korumalı süreç listesi** (lsass, csrss, dwm, systemd, launchd, WindowServer…) sonlandırılmaz ve askıya alınmaz.
- Optimizer önerileri uygulanmadan önce PID ile başlangıç zamanı yeniden doğrulanır, böylece PID yeniden kullanılmışsa yanlış sürece dokunulmaz.
- Otomasyon motoru varsayılan olarak **kapalıdır**. Gelen kurallar dry-run modundadır. Canlı bir `terminate` kuralı mutlaka belirli bir süreç adı içermelidir.
- AI endpoint'leri yalnızca **loopback** adreslerine bağlanır. Uzak host için endpoint bazında açık izin gerekir. API anahtarları yalnızca yerel yapılandırma dosyasında tutulur.
- Web katmanına yalnızca `core:default` izni verilir; shell veya fs eklentisi yoktur. Katı bir CSP uygulanır.
- Real-time öncelik bilerek sunulmaz.

Yapılandırma dosyası: `<app config dir>/binnacle.json` (Windows `%APPDATA%\com.smyrnapergamum.binnacle`, Linux `~/.config/com.smyrnapergamum.binnacle`, macOS `~/Library/Application Support/com.smyrnapergamum.binnacle`).

---

## Proje yapısı

```
binnacle-resource-manager/
├─ index.html · package.json · vite.config.js · LICENSE
├─ .github/  workflows/build.yml · release-notes.md
├─ docs/     screenshots/ · brand/binnacle-icon-1024.png
├─ public/binnacle.svg               ikon (kaynak)
├─ src/
│  ├─ main.js                        router, olay aboneliği, tema
│  ├─ styles.css                     tasarım token'ları (dark/light)
│  ├─ lib/  api.js · store.js · charts.js · fmt.js · ui.js · mock.js
│  └─ views/ dashboard · cpu · memory · storage · network · gpu · ai ·
│            processes · allocation · power · automation · diagnostics ·
│            integrity · events · settings
└─ src-tauri/
   ├─ tauri.conf.json · capabilities/default.json · icons/
   └─ src/
      ├─ lib.rs (IPC komutları + selftest + testler) · main.rs
      ├─ model.rs · state.rs · sampler.rs
      ├─ analytics.rs · optimizer.rs · automation.rs · integrity.rs · stress.rs
      ├─ ai.rs · gpu.rs
      └─ platform/ mod.rs · windows.rs · linux.rs · macos.rs · fallback.rs
```

## Yol haritası

- Disk queue depth / latency (ETW, blktrace, IOKit)
- Intel Arc ve Windows'ta AMD GPU desteği (vendor SDK'ları)
- macOS'ta thread listesi (yetkili yardımcı süreç)
- Kalıcı uzun dönem telemetri (SQLite) ve günler arası karşılaştırma
- AI tarafında istek başına gecikme, model yükleme süresi, GPU-katman dağılımı
- Kernel IPC backend'i (kendi OS'un için `platform/myos.rs`)

## Lisans

[MIT](LICENSE) © 2026 smyrna-pergamum
