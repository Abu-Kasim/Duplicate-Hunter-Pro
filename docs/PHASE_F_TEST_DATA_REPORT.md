# Phase F - Test Data Report

Date: 2026-12-19
Status: dataset regenerated from 100% synthetic media and independently verified.
Verification level: **INTEGRATION TESTED** (byte-level hashes, container parsing,
VLC demux/decode logs). **WEBVIEW2 / OWNER GUI VERIFIED: not yet** - requires the
installed application on the owner's desktop.

## 1. Location and generators

| Item | Path |
| --- | --- |
| Dataset (outside Git) | `C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\dataset` |
| Manifest (SHA-256 per file) | `C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\manifest.csv` |
| Dataset generator | `C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\generate-dataset.ps1` |
| Synthetic media generator | `C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\make-synthetic-media.ps1` |
| Media staging (pre-copy) | `C:\DHP-Test-Data\Documents\DHP-GUI-Test-Data\synthetic-media-staging` |

No Windows sample, VLC sample or internet content is used as a source. The WAV is
a computed 440 Hz sine, the AVI frames are drawn pixel by pixel in code, and the
MP3/MP4/WebM are VLC transcodes of those synthetic sources.

Environment: Windows 11, PowerShell 7 (`pwsh`), VLC 3.0.24.0.
No ffmpeg / ffprobe / MediaInfo was installed; VLC demux and decoder logs were used
as the independent media verifier.

## 2. Expected results

| Metric | Value |
| --- | --- |
| Total files | **33** |
| Duplicate groups | **4** |
| Duplicate files (members of groups) | **11** |
| Unique contents | **22** |
| Recoverable storage (sum of (members-1) x size) | **2,090 bytes** |

Duplicate groups (by content, SHA-256):

| Group | Members | Size each |
| --- | --- | --- |
| `duplicates\pair-a.txt`, `pair-b.txt`, `nested\deeper\pair-c.txt`, `مجلد\نسخة.txt` | 4 | 27 B |
| `duplicates\triple-1.bin`, `triple-2.bin`, `triple-3.bin` | 3 | 256 B |
| `images\sample.png`, `images\sample-png-copy.png` | 2 | 1,477 B |
| `duplicates\ملف عربي.txt`, `نسخة.txt` | 2 | 20 B |

`same-size-1.dat` and `same-size-2.dat` have identical size (4 B) but different
content - they must **not** be grouped. `unique-1.txt` and `unique-2.txt` are both
15 B with different content - also not a group.

## 3. Media verification (independent, via VLC)

| File | Container | Video codec | Audio codec | Duration | Size |
| --- | --- | --- | --- | --- | --- |
| `audio\sample.wav` | WAV | - | PCM 44.1 kHz mono 16-bit | 1.000 s | 88,244 |
| `audio\sample.mp3` | MPEG audio | - | MPEG-1 Layer III 128 kbps CBR 44.1 kHz mono | ~0.89 s | 14,210 |
| `video\sample.avi` | AVI (RIFF) | rawvideo DIB 160x120 24bpp 30 fps, 30 frames | PCM 44.1 kHz 16-bit | 1.000 s | 1,816,774 |
| `video\sample.mp4` | ISO-BMFF | H.264 (`avc1`) | AAC (`mp4a`) | 0.976 s (mvhd 87812/90000) | 39,264 |
| `video\sample.webm` | Matroska/EBML | **none** (see limitation) | Vorbis (`A_VORBIS`) | ~0.897 s | 6,416 |

Evidence: VLC demux logs identified the tracks and codecs
(`avi demux: stream[0] video 160x120 24bpp 30.000000fps`,
`mp4 demux: adding track[Id 0x2] video`, `mkv demux: Track CodecId=A_VORBIS`),
and the decoders actually opened (`rawvideo`, `araw`, `avcodec`, `faad`,
`mpg123`, `vorbis`).

### Known media limitations

1. **WebM has no video track.** The installed VLC build has no VP8/VP9 encoder
   (`avcodec encoder error: cannot find encoder Google/On2's VP8 Video`), so a
   video WebM cannot be produced locally without external content. The sample is
   audio-only. The previous fixture had the same limitation (no `V_VP8`/`V_VP9`).
   Do not report WebM video playback as tested.
2. **AVI playback in WebView2 is not expected.** The AVI is a valid RIFF-AVI file
   and passes the application's container signature check, but Chromium/WebView2
   has no AVI support. The expected GUI result is a clear "codec unsupported"
   message, not playback.
3. **Arabic PDF text is rasterized.** Standard PDF base fonts cannot shape
   Arabic, so the Arabic text is drawn by GDI+ into a JPEG embedded in a valid
   PDF (`pdf\arabic.pdf`, 13,272 B). The viewer renders Arabic visually, but the
   text layer is not selectable/searchable.

## 4. Independent verification performed

| Check | Method | Result |
| --- | --- | --- |
| File count and hashes | Re-hashed all 33 files with `Get-FileHash` and compared to `manifest.csv` | 33 rows, **0 mismatches** |
| Duplicate groups | Recomputed SHA-256 groups independently of the app | exactly 4 groups / 11 duplicates / 22 unique |
| Dataset media = synthetic staging | Compared SHA-256 of each copied media file | identical for WAV, MP3, MP4, WebM, AVI |
| Arabic filenames on disk | Enumerated code points | `ملف عربي.txt`, `نسخة.txt`, `مجلد\نسخة.txt` (U+0645..., correct) |
| AVI header | Parsed `avih` fields | 160x120, 30 frames (read at avih+8+32/36/16) |
| Arabic PDF structure | Parsed `startxref`/xref entries and stream lengths | 5/5 object offsets valid, DCTDecode stream 12,594 B declared = actual, JPEG SOI present, `%%EOF` |
| Corrupted samples | Opened with System.Drawing / header check | `corrupted.png` rejected, `corrupted.pdf` has no `%PDF` header |
| Edge cases | Size/content check | `empty.txt` 0 B, `misleading.mp4` is text, `unsupported.xyz` is text, `large.bin` 52,428,800 B |
| GIF animation | `GetFrameCount(Time)` | `animated.gif` = 2 frames |

## 5. File inventory (SHA-256)

| Relative path | Size | SHA-256 |
| --- | --- | --- |
| `audio\sample.mp3` | 14210 | A6167CA428C77005D9FEBCC2702778F8782B266C240063C098CA5C5790E0D636 |
| `audio\sample.wav` | 88244 | E22ACB30FA69C6E77414BDB28943E634C9EB776D29647F65820155AFE83B6998 |
| `duplicates\مجلد\نسخة.txt` | 27 | 9DF20EF53718C67AF7B51A230FADA9F2F92B8234A4DF301AA916EC8950833CA2 |
| `duplicates\ملف عربي.txt` | 20 | D3B50A28F12A73D8803309B0D3507F626F3C0E47946565448415A4D5FF2A8C7F |
| `duplicates\نسخة.txt` | 20 | D3B50A28F12A73D8803309B0D3507F626F3C0E47946565448415A4D5FF2A8C7F |
| `duplicates\nested\deeper\pair-c.txt` | 27 | 9DF20EF53718C67AF7B51A230FADA9F2F92B8234A4DF301AA916EC8950833CA2 |
| `duplicates\pair-a.txt` | 27 | 9DF20EF53718C67AF7B51A230FADA9F2F92B8234A4DF301AA916EC8950833CA2 |
| `duplicates\pair-b.txt` | 27 | 9DF20EF53718C67AF7B51A230FADA9F2F92B8234A4DF301AA916EC8950833CA2 |
| `duplicates\same-size-1.dat` | 4 | 63C1DD951FFEDF6F7FD968AD4EFA39B8ED584F162F46E715114EE184F8DE9201 |
| `duplicates\same-size-2.dat` | 4 | 4A8D8134F29B0B7B60C126F5532BC9F5D9BB73037373CF6FB872D81F1DCEFDFD |
| `duplicates\triple-1.bin` | 256 | 40AFF2E9D2D8922E47AFD4648E6967497158785FBD1DA870E7110266BF944880 |
| `duplicates\triple-2.bin` | 256 | 40AFF2E9D2D8922E47AFD4648E6967497158785FBD1DA870E7110266BF944880 |
| `duplicates\triple-3.bin` | 256 | 40AFF2E9D2D8922E47AFD4648E6967497158785FBD1DA870E7110266BF944880 |
| `duplicates\unique-1.txt` | 15 | AC926462BCB574F029D529A1B04FA023FD06CF62D3104A79B49746B097C3D27C |
| `duplicates\unique-2.txt` | 15 | C1D8572D7593432C1DF5BC7E5CC9857BFA5499778C6ECA36CD4E6011666AA02A |
| `edge-cases\corrupted.pdf` | 300 | F39AE209F34DDB25E35508D3EC201AE114256D3BE3689300B4B6124FD7F5ADDE |
| `edge-cases\corrupted.png` | 200 | 883DD0CD04B462FC09A6EC733C658DE5250AA8942B2229631F45536ACB2DD770 |
| `edge-cases\empty.txt` | 0 | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 |
| `edge-cases\large.bin` | 52428800 | 1E6BD44297397D9DD33BD45CB589517E0A3184541029601B34DE5B64EC5BF14B |
| `edge-cases\misleading.mp4` | 25 | 7AE1F49D6185C093B92FE31B12F89789168FBA392E558458EC4AAD6DD5A0EBCB |
| `edge-cases\unsupported.xyz` | 28 | 7E130736AFB259B21BDA525D8406C73BF1A107254E17668D7E52911C8E8AE6D8 |
| `images\animated.gif` | 85 | 4A81057EE0E87799BEAA2932F2ECC846A0EB243751905AB0BD15E83DD002FFB0 |
| `images\sample-png-copy.png` | 1477 | B61EBB5DA31BEF884308AB4C07BF9A462D1026BF6303A065B72E5B16B7B28E41 |
| `images\sample.bmp` | 256054 | 997EF797590BA53697C647F266BFC3F4022352CD6F82EC0AF0A70B6F94B9520C |
| `images\sample.gif` | 10970 | 223AED88799AF5A40390A74F0B3AA95ECD51663B11E1E5C79E91EE664455FCE6 |
| `images\sample.jpg` | 5094 | 9E30A59AC36544D386E2D231D5747098E022F8ACA0396A0043C31F1328033048 |
| `images\sample.png` | 1477 | B61EBB5DA31BEF884308AB4C07BF9A462D1026BF6303A065B72E5B16B7B28E41 |
| `pdf\arabic.pdf` | 13272 | DD4784C50B02204A10BAEA4145E22AA26277C2B2BF672CB489C40424ABB8420D |
| `pdf\english-multipage.pdf` | 1135 | CB5FA4E928E239B3ED9DA92911EB514DED6EF14DB2FDBB8C0785D64147110B6D |
| `pdf\english-single.pdf` | 612 | 2574E03B7E9A4C9C45EE59135CBFB4E1A9B7EA5D65010237E4AB84CC75C6A6C9 |
| `video\sample.avi` | 1816774 | F1FC98F4ECF937AB73335665B0FD9BA943BDC8483A31D6A963C9FF4DCB5CFCBC |
| `video\sample.mp4` | 39264 | 36BBEC8590AE05A73D95ADCD3846B3213CCE1986E6D2808468E9508BAC761818 |
| `video\sample.webm` | 6416 | E4E608B5BFB762CE45731D40F42745E2BFCC5DEA6ED96F9CEEA3DC8700DD94A8 |

## 6. Not verified here

- Rendering/playback inside the real WebView2 window (guide: `docs/PHASE_F_MANUAL_ACCEPTANCE_GUIDE.md`).
- WebM video playback (no video track could be produced).
- Arabic text layer in PDF (rasterized by design).

---

## 7. Independent verification of the GUI scan (71 groups / 142 files)

This section covers the GUI scan of `C:\DHP-Test-Data\Documents\001` (not the dataset above). The figure was computed with PowerShell 7 and SHA-256 via `Get-FileHash` - fully independent of the application's BLAKE3:

```powershell
$dir = 'C:\DHP-Test-Data\Documents\001'
$rows = Get-ChildItem $dir -Recurse -File -Force | ForEach-Object {
    [pscustomobject]@{
        Rel  = $_.FullName.Substring($dir.Length + 1)
        Size = $_.Length
        Sha  = (Get-FileHash $_.FullName -Algorithm SHA256).Hash
    }
}
$groups = $rows | Group-Object Sha | Where-Object { $_.Count -ge 2 }
"total files: $($rows.Count)"
"duplicate groups: $($groups.Count)"
"duplicate files: $(($groups | Measure-Object Count -Sum).Sum)"
"unique contents: $(($rows | Group-Object Sha | Where-Object Count -eq 1).Count)"
```

Real output (with `-Force` so hidden files are included, as the application does):

```
total files: 142
duplicate groups: 71
duplicate files: 142
unique contents: 0
```

The first run without `-Force` reported 140 files / 70 groups; the difference is exactly two hidden 4,096-byte macOS resource files (`._*.mp3`), which form one more identical pair. The application reported 142 files and 71 groups, matching the `-Force` computation exactly. Every group is a pair (142 = 71 x 2).
