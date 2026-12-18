import type { PreviewContent } from "../types/preview";

export type ViewerKind =
  | "image"
  | "text"
  | "media-video"
  | "media-audio"
  | "unsupported"
  | "error";

/** Chooses the viewer for a preview payload (one strategy per kind). */
export function viewerKindFor(content: PreviewContent): ViewerKind {
  switch (content.kind) {
    case "image":
      return "image";
    case "text":
      return "text";
    case "media":
      return content.mediaKind === "video" ? "media-video" : "media-audio";
    case "unsupported":
      return "unsupported";
    default:
      return "error";
  }
}
