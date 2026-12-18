# Owner GUI Validation Guide

Validation build (not a public release):

- Source commit: `de21f225d9c61d48a367778e972d3372897196af` (branch `main`)
- Installer: `Duplicate Hunter Pro_0.1.0_x64-setup.exe`
- Size: 2,803,031 bytes
- SHA-256: `928B0EBC6A8F189DA19737F1275E76C7A777AB3F0B1BFAC2D67168266A3AFA5D`
- Unsigned: SmartScreen may warn. Verify the hash before running:
  `Get-FileHash ".\Duplicate Hunter Pro_0.1.0_x64-setup.exe" -Algorithm SHA256`
- Installer path: `src-tauri\target\release\bundle\nsis\`

## Prepare a test dataset

Run this in PowerShell (creates files under your Temp folder, never touches your documents):

```powershell
$root = Join-Path $env:TEMP "dhp-gui-test"
Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$root\sub\deeper" | Out-Null
# 1. identical text files with different names
Set-Content "$root\report.txt" "duplicate content"
Set-Content "$root\report-copy.txt" "duplicate content"
# 2. identical files in different folders
Set-Content "$root\sub\note.md" "nested duplicate"
Set-Content "$root\sub\deeper\note-copy.md" "nested duplicate"
# 3. multiple copies
1..3 | ForEach-Object { Set-Content "$root\multi-$_.bin" "three copies" }
# 4. same size, different content (must NOT be grouped)
Set-Content "$root\size-a.dat" "AAAA"
Set-Content "$root\size-b.dat" "BBBB"
# 5. a unique file
Set-Content "$root\unique.bin" "nothing else like me"
# 6. Arabic filenames
Set-Content "$root\ملف عربي.txt" "محتوى مكرر"
Set-Content "$root\نسخة عربية.txt" "محتوى مكرر"
# 7. images for the preview test (same image under two names)
Add-Type -AssemblyName System.Drawing
$bitmap = New-Object System.Drawing.Bitmap 320, 200
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.Clear([System.Drawing.Color]::DarkCyan)
$graphics.FillEllipse([System.Drawing.Brushes]::Gold, 40, 40, 200, 100)
$graphics.Dispose()
$bitmap.Save("$root\image-a.png", [System.Drawing.Imaging.ImageFormat]::Png)
$bitmap.Save("$root\image-b.png", [System.Drawing.Imaging.ImageFormat]::Png)
$bitmap.Save("$root\image-c.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg)
$bitmap.Save("$root\image-d.bmp", [System.Drawing.Imaging.ImageFormat]::Bmp)
$bitmap.Dispose()
Get-ChildItem $root -Recurse | Select-Object FullName
```

Expected duplicate groups: **5** (report pair, nested pair, three copies, Arabic pair, two identical PNGs).

## Checklist

| # | Test | Steps | Expected result |
| --- | --- | --- | --- |
| A | Install and first launch | Run the installer, open the app | Wizard completes; dashboard opens; the logo appears in the window/taskbar and Start Menu shortcut |
| B | Select a directory | Scan Files → Add Folder → choose `%TEMP%\dhp-gui-test` | Native picker opens; the path is listed; choosing it twice is rejected as duplicate |
| C | Start a scan | Start Scan | Button starts; Start disabled during the scan; Cancel enabled |
| D | Progress and completion | Watch the counters | Discovered/hashed/groups/errors increase; final summary says completed with 0 errors |
| E | Open results | Duplicate Results → select the session | 5 groups, 11 duplicate files, summary cards match |
| F | Expand groups | Show files on a group | Members listed with full path and size; "Load more" appears only if > 100 members |
| G | Open an image preview | Expand the PNG group → Preview | The cyan/gold image appears |
| H | Switch previews | Close; preview `image-c.jpg` | The new preview corresponds to the second file; the old image never flashes or remains |
| I | Arabic RTL | Switch to العربية | Sidebar on the right, text right-aligned, paths left-to-right, dialogs readable |
| J | English LTR | Switch to English | Layout mirrors back; nothing clipped |
| K | Uninstall and data | Uninstall from Windows Settings | Program removed; `%APPDATA%\com.duplicatehunter.pro` kept; reinstalling shows the old history |

## What to report back

For each item: PASS/FAIL, and for failures the exact steps, expected and actual result, and a screenshot if possible. Do not modify files while a scan runs unless testing that case.
