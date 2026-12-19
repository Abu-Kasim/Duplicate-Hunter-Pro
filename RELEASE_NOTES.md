# Duplicate Hunter Pro 0.1.0 — Beta Release Notes

Local-first Windows desktop application for finding exact duplicate files and
managing them safely. Nothing is uploaded anywhere.

## Package

| Item | Value |
| --- | --- |
| Installer | `Duplicate Hunter Pro_0.1.0_x64-setup.exe` (NSIS, 3,332,107 bytes) |
| SHA-256 | `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA` |
| Built from | commit `f97f69d` on `feature/multiformat-preview` (MIT licensed) |
| Product name | Duplicate Hunter Pro |
| Bundle identifier | `com.duplicatehunter.pro` |
| Version | 0.1.0 (Beta) |
| Platform | Windows 11 x64 (WebView2 required; preinstalled on Windows 11) |

Verify the download before running it:

```powershell
Get-FileHash ".\Duplicate Hunter Pro_0.1.0_x64-setup.exe" -Algorithm SHA256
```

## Important notices

- **The installer is not code-signed.** Windows SmartScreen may warn you.
  Only run the installer if its SHA-256 matches the value above.
- **Permanent deletion does not guarantee physical erasure.** Files deleted
  from quarantine are removed with normal Windows deletion; on SSDs the data
  may persist physically (wear levelling). There is no secure-erase claim.
- Quarantine is reversible: files can be restored to their original path.

## What is included

- Recursive scanning of selected folders and drives with exclusions and an
  optional subfolder limit.
- Streaming BLAKE3 hashing with stability verification (files that change
  during hashing are rejected, never grouped).
- Exact duplicate detection with hardlink-aware grouping.
- Results browser with filters, ordering and duplicate/recoverable summaries.
- In-app preview: images (PNG, JPEG, WebP, BMP, GIF), audio (MP3, WAV, FLAC, OGG, M4A),
  video (MP4, WebM, MOV, AVI, MKV per available WebView2 codec), PDF and common text files.
- CSV / JSON / HTML report export.
- Safe quarantine with verified moves (no overwrite), restore, and
  confirmed permanent deletion.
- Full audit trail in SQLite (`operations`, `quarantine_items`).
- Scan history and crash recovery.
- English and Arabic interface with RTL support.
- Settings: language, hash reuse policy, hashing workers.

## Installation and uninstallation

Install (no administrator rights needed; per-user installation):

1. Verify the SHA-256.
2. Run the installer and follow the wizard (or `/S` for a silent install).
3. The application is installed in
   `%LOCALAPPDATA%\Duplicate Hunter Pro`.

Uninstall: Windows Settings → Apps, or run
`%LOCALAPPDATA%\Duplicate Hunter Pro\uninstall.exe`.
**Your data is kept**: the database and quarantine remain in
`%APPDATA%\com.duplicatehunter.pro`. Delete that folder manually only if you
are sure you no longer need your history or quarantined files.

## Known limitations (Beta)

- The visual check of the Arabic and English interface is pending a human
  review on a real device.
- Real power loss has not been tested (recovery is verified by simulation).
- Concurrent instances of the application are not supported.
- Insufficient-disk-space behavior during transfers is code-reviewed but not
  tested.
- The 100k-file scan is correct but was measured at 32 files/s for one
  pathological dataset; large scans can be slow.
- HDD performance has not been measured (SSD only).
- The installer is unsigned; no automatic updates are provided.

## Data locations

| Data | Path |
| --- | --- |
| Database (history, audit log) | `%APPDATA%\com.duplicatehunter.pro\dhp.sqlite3` |
| Quarantine | `%APPDATA%\com.duplicatehunter.pro\quarantine\` |
| Installation | `%LOCALAPPDATA%\Duplicate Hunter Pro\` |

Back up by closing the application and copying the `%APPDATA%\com.duplicatehunter.pro`
folder. See the user guide for the verified restore procedure.

---

# ملاحظات الإصدار 0.1.0 (بيتا) — بالعربية

تطبيق سطح مكتب لويندوز يعمل محلياً بالكامل لاكتشاف الملفات المكررة المتطابقة
وإدارتها بأمان. لا يُرفع أي ملف أو بيانات إلى الإنترنت.

| البند | القيمة |
| --- | --- |
| المثبّت | `Duplicate Hunter Pro_0.1.0_x64-setup.exe` (NSIS، 3,332,107 بايت) |
| SHA-256 | `E4F702A958230444B234FA84CB06493DADCEFDEA3371D6DBF47E9ECF15F5C6EA` |
| المصدر | الالتزام `f97f69d` على `feature/multiformat-preview` (رخصة MIT) |
| معرف الحزمة | `com.duplicatehunter.pro` |
| الإصدار | 0.1.0 (بيتا) |

**تنبيهات مهمة**:
- **المثبّت غير موقّع رقمياً**، وقد يعرض SmartScreen تحذيراً. شغّله فقط إذا
  طابقت بصمة SHA-256 القيمة أعلاه.
- **الحذف النهائي لا يضمن المحو الفيزيائي** للبيانات، خصوصاً على أقراص SSD.
- الحجر المؤقت قابل للاستعادة دائماً إلى المسار الأصلي.

**التثبيت**: لا يحتاج صلاحيات Administrator (تثبيت للمستخدم الحالي في
`%LOCALAPPDATA%\Duplicate Hunter Pro`).

**الإزالة**: من إعدادات ويندوز أو بتشغيل `uninstall.exe`. **بياناتك تبقى** في
`%APPDATA%\com.duplicatehunter.pro` (قاعدة البيانات والحجر المؤقت).

**حدود معروفة في بيتا**: المراجعة البصرية للواجهة العربية/الإنجليزية معلّقة على
مراجعة بشرية؛ انقطاع الطاقة الحقيقي لم يُختبر (الاسترداد مثبت بالمحاكاة)؛ لا دعم
لتشغيل نسختين معاً؛ الأداء على HDD غير مقاس.
