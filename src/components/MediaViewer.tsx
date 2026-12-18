import { useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n";
import type { FilePreview, PreviewContent } from "../types/preview";

type MediaContent = Extract<PreviewContent, { kind: "media" }>;

/**
 * Embedded video/audio player over the bounded dhpmedia stream.
 *
 * Codec support is decided by WebView2, not the extension: an unsupported
 * codec fires `onError` and a clear message is shown instead of a dead player.
 * The stream is released (paused, src removed, reloaded empty) whenever the
 * file changes or the dialog unmounts.
 */
export function MediaViewer({ preview }: { preview: FilePreview }) {
  const { t } = useI18n();
  const content = preview.content as MediaContent;
  const mediaRef = useRef<HTMLMediaElement | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
    // Capture the element now: React detaches refs before passive-effect
    // cleanup runs, so reading the ref inside the cleanup would be too late.
    const element = mediaRef.current;
    return () => {
      if (element) {
        element.pause();
        element.removeAttribute("src");
        element.load();
      }
    };
  }, [preview.fileId]);

  if (failed) {
    return <p className="text-xs text-warning">{t("preview.codecUnsupported")}</p>;
  }

  const attach = (element: HTMLMediaElement | null) => {
    mediaRef.current = element;
  };
  const shared = {
    controls: true,
    src: content.url,
    preload: "metadata" as const,
    onError: () => setFailed(true),
    className: "mx-auto w-full",
  };

  return content.mediaKind === "video" ? (
    <video ref={attach} {...shared} className="mx-auto max-h-[70vh] w-full" />
  ) : (
    <audio ref={attach} {...shared} />
  );
}
