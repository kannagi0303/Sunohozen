<p align="center"><img src="assets/sunohozen.svg" width="112" alt="Sunohozen"></p>
<h1 align="center">スノホゼン<br>- Sunohozen -</h1>
<p align="center">為每一份創作，留下完整的記憶。</p>
<p align="center">Windows · Rust + GPUI · MIT</p>

**Sunohozen** 是給 Suno 創作者的非官方 Windows 備份工具。你可以把作品資料、歌詞、封面與分析保存在本機，也能加入創作筆記、管理多版封面，並將翻唱、延伸或重製作品整理成家族。作品保存在一般資料夾中，可直接複製到其他磁碟。

> Sunohozen is an independent, open-source backup and archival tool for Suno creators. It is not affiliated with, endorsed by, or sponsored by Suno Inc.

## 開始使用

1. 將 `Sunohozen.exe` 放入有寫入權限的資料夾並開啟。若從原始碼開始，請參閱下方建置說明。
2. 選擇「連結 Suno」並在瀏覽器完成授權，或選「僅使用本機」整理既有作品。
3. 從書架開啟歌曲，按「備份」。可在內頁核對已保存的封面、歌詞及作品資料。
4. 需要離線播放時再選擇「下載」，確認格式與額度。**備份不包含音訊**，清單中的雲端圖示也不代表已有本機副本。

## 本機資料與搬移

```text
Sunohozen/
├── Sunohozen.exe
├── Sunohozen.yaml
├── Songs/
│   └── <UUID v7>/
│       ├── song.yaml
│       ├── note.md
│       ├── covers/
│       └── audio/
└── Data/
    ├── Families/
    ├── Cache/
    └── Tools/
```

歌曲資料夾使用本機識別碼，與 Suno ID 分開，同名歌曲也能並存。筆記、封面、音訊與部分子目錄依使用情況建立。請定期將資料複製到另一顆磁碟。

- **搬移作品庫**　先關閉程式，將 `Songs/`、`Data/` 和 `Sunohozen.yaml` 一併複製到新執行檔旁。請保留 `Data/Families/` 中手動整理的版本關係。換電腦時需重新連結帳號。
- **從 SunoLibrary 升級**　將新執行檔放在原作品庫根目錄。第一次啟動若找不到新設定，程式會複製 `SunoLibrary.yaml`，保留原檔。新舊設定同時存在時使用 `Sunohozen.yaml`。請勿同時執行兩版。
- **更早的目錄格式**　若仍使用 `groups/` 和 `settings.yaml`，請先完整備份，再於新目錄將歌曲放入 `Songs/`、家族資料放入 `Data/Families/`，並將設定檔命名為 `Sunohozen.yaml`。避免覆蓋現有資料。

## 書架與帳號

書架合併本機收藏與上次取得的 Suno 清單。點擊單曲開啟歌曲內頁，多版本作品先開啟家族頁。播放鍵獨立操作，切換頁面不會換歌。可用 Esc 回到上一頁。只有新版官方時間軸能啟用歌詞同步。

首次啟動可選「連結 Suno」或「僅使用本機」。之後可從標題列帳號選單重連、切換帳號或解除本機連結。個人檔案可查看應用程式使用的權限、方案與生成、下載、視覺額度。若 Suno 核發續期憑證，程式會使用 Windows 認證管理員保存，每次啟動先顯示上次資料，再於背景連線並查詢額度。已連結的帳號每次啟動會檢查一次作品清單，也可從標題列右側選單點「檢查更新」。上次的作品 ID、標題、建立時間、一般封面網址、清單提供的部分歌曲資料、個人檔案摘要與額度保存在目前使用者的 `%LOCALAPPDATA%\SunoLibrary\`，沿用舊版位置。解除本機連結會移除本機憑證，不會撤銷遠端授權或刪除快取檔。

## 播放與歌詞

播放列上方顯示當前歌詞與下一句。點歌詞可回到歌曲內頁，內頁的歌詞可拖曳跨行選取並按 Ctrl+C 複製。以本機音訊播放時，雙擊同步歌詞可從該句播放。只有舊版時間軸或缺少時間軸時，請在歌曲內頁按「更新時間軸」。此操作只取得該曲的官方時間軸，保留原始歌詞。高亮精度依 Suno 提供的文字片段而定。

點歌曲內頁的本機封面可開啟全部封面。點縮圖只切換預覽，按「設為目前封面」才變更選擇。可檢視原圖、開啟資料夾或新增圖片。若原本未設定封面，首次新增時會採用第一張。

播放超過三秒時按上一首會回到曲首。可切換順序、亂序或單曲循環。暫停五秒後播放列會收起，按同一首歌的播放鍵即可繼續。

## 備份與音訊

作品簡介（caption）和生成時使用的提示詞分開保存。歌曲內頁可查看可用的生成參數、來源關係、社群統計與音樂分析。各欄位依官方回傳資料而定，沒有提供時可能留空。

雲端作品會顯示官方清單提供的封面。只有已有本機音訊的作品會顯示播放鍵。順序與亂序播放均跳過沒有音訊的作品。可先備份資料與封面，再從內頁下載音訊。

按「備份」會保存作品資料、封面、歌詞與官方分析。分析尚未完成時可稍後再備份。現有歌詞與本機指定封面會保留。「檢查更新」可更新官方清單提供的播放等統計。備份不會解鎖或下載音訊。下載 WAV 並無損轉存 FLAC 需要自行提供 FFmpeg，放在資料根目錄下的 Data/Tools/ffmpeg/ffmpeg.exe。可能扣下載額度時，請先核對程式中的確認提示。

## 編輯、版本與匯出

可從書架新增本機作品，在內頁編輯資料、預覽 Markdown 筆記。保存前請核對歌詞與 Suno ID，填入後不能透過一般編輯替換。

備份雲端作品時，若有同名且尚未填入 Suno ID 的本機作品，可先檢視作品再按「核對連結」。確認後只填入 ID，需再按「備份」取得官方資料。不同作品請選「另建備份」。

使用「選取作品」勾選本機作品，再從「查看已選」編輯作品家族。也可從「版本管理」編輯既有家族。指定根作品、各版本的上層、類型和名稱後，核對關係再保存。

「查看已選」可另存 Markdown 或選「佈署網站」。網站會在選定位置建立全新的 Suno-UUID 子目錄，包含作品識別碼、家族關係與所選內容。預設只勾歌名。若包含音訊，原始音訊標籤也可能公開。請先在非公開目錄檢查內容，選擇 NAS 對外資料夾可能使檔案立即公開。

## 從原始碼建置

在 Windows 安裝 Rust stable（MSVC）、Visual Studio Build Tools 的 C++ 桌面開發工具及 Windows SDK。於專案根目錄執行：

```powershell
cargo run --locked
```

`cargo run`、`target/debug/Sunohozen.exe` 和 `target/release/Sunohozen.exe` 共用原始碼專案根目錄的作品庫。將執行檔複製到其他位置時，程式會改用執行檔所在資料夾。

```powershell
cargo fmt --check
cargo build --locked
cargo build --release --locked
```

發行版輸出至 `target/release/Sunohozen.exe`。圖示與網站範本已嵌入執行檔。只有修改網站時才需在 `site/` 執行 `pnpm install --frozen-lockfile`、`pnpm typecheck` 和 `pnpm build`，再重新建置桌面程式。

## 授權與商標

本專案原創程式碼採用 [MIT 授權](LICENSE)。第三方元件保留各自授權，詳見 [第三方聲明](THIRD_PARTY_NOTICES.md)。授權不涵蓋使用者作品或第三方商標權。

Suno 為 Suno Inc. 的商標。Sunohozen 為獨立開發的非官方工具，與 Suno Inc. 無隸屬、合作、贊助或背書關係。請僅備份有權存取及保存的作品，並遵守 [Suno 服務條款](https://suno.com/terms)。
