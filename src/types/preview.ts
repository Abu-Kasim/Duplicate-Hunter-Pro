/**
 * Frontend mirror of `src-tauri/src/preview/mod.rs`.
 */

export type PreviewContent =
  | { kind: "image"; mime: string; dataBase64: string }
  | { kind: "text"; content: string; truncated: boolean }
  | { kind: "media"; mediaKind: "video" | "audio"; mime: string; url: string; extension: string }
  | { kind: "pdf"; url: string; size: number }
  | { kind: "unsupported"; extension: string | null }
  | { kind: "missing" }
  | { kind: "access_denied" }
  | { kind: "too_large"; size: number; limit: number }
  | { kind: "corrupted"; message: string };

export interface FilePreview {
  fileId: number;
  path: string;
  name: string;
  size: number;
  content: PreviewContent;
}
