# IV-01 Build Repair Report

Date: 2026-12-18 · Branch `fix/runtime-reliability` · Repair commit
`5797f370d7ff4ef64c3bbf565cc97a6c60c09e6a` (parent `d090c19`)

## 1. Real cause

`src/components/MediaViewer.test.tsx:59` built the second preview as:

```ts
content: { ...preview.content, url: "http://dhpmedia.localhost/8" },
```

`preview.content` is typed as the whole `PreviewContent` union
(`src/types/preview.ts:5-14`). Spreading a union widens the result to a union
of object literals with an extra `url` property, and TypeScript rejects
`url` because it does not exist on the `image`, `text`, `pdf` (etc.) variants:

```
TS2322: Object literal may only specify known properties,
and 'url' does not exist in type '{ kind: "image"; mime: string; dataBase64: string; }'
```

Because `npm run build` is `tsc && vite build`, the type error blocked the
production frontend build (exit code 2) - the IV-01 finding.

## 2. File and lines changed

`src/components/MediaViewer.test.tsx` lines 56-60 (one hunk, 9 insertions,
1 deletion).

## 3. Before / after

Before:

```ts
const next: FilePreview = {
  ...preview,
  fileId: 8,
  content: { ...preview.content, url: "http://dhpmedia.localhost/8" },
};
```

After:

```ts
const next: FilePreview = {
  ...preview,
  fileId: 8,
  // The union spread loses its narrowing, so the media payload is built
  // explicitly (fully typed, no assertion).
  content: {
    kind: "media",
    mediaKind: "video",
    mime: "video/mp4",
    url: "http://dhpmedia.localhost/8",
    extension: "mp4",
  },
};
```

No `any`, no type assertion. The test still checks the real behaviour: the
same `MediaViewer` receives a different media URL and must release the
previous source. The literal is checked against the `media` variant by the
compiler, so the test data is proven correct rather than silenced.

No production type was changed, so no other consumer of `PreviewContent` is
affected (`src/components/MediaViewer.tsx`, `PdfViewer.tsx`,
`PreviewDialog.tsx`, `src/utils/previewKind.ts` unchanged).

## 4. Actual test results

| Command | Result |
| --- | --- |
| `npm run typecheck` | **PASS** |
| `npm run build` | **PASS**, exit code 0 (only the pre-existing chunk-size advice from the pdf.js bundle) |
| `npm test` | **25 passed** (7 files) |
| `cargo fmt --check` | OK |
| `cargo check` | OK, no warnings |
| `cargo test` | **155 passed, 0 failed** (+16 ignored heavy tests) |
| `cargo clippy --all-targets` | **0 warnings** |

The diff was reviewed: it contains only this test hunk.

## 5. New commit

`5797f370d7ff4ef64c3bbf565cc97a6c60c09e6a` on `fix/runtime-reliability`.

## 6. Remaining warnings or failures

- None from TypeScript, Vite, rustc or clippy.
- Pre-existing Vite advice about the frontend chunk size (pdf.js) - a
  performance note, not an error.
- The independent report's runtime items (memory cycles, WebView2 observation,
  network monitoring during activities) remain NOT VERIFIED; they need the
  GUI and the owner, and this repair does not change that.
