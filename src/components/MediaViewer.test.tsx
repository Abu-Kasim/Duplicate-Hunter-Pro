// @vitest-environment jsdom
import { cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import type { FilePreview } from "../types/preview";
import { MediaViewer } from "./MediaViewer";

const preview: FilePreview = {
  fileId: 7,
  path: "C:\\data\\clip.mp4",
  name: "clip.mp4",
  size: 1024,
  content: {
    kind: "media",
    mediaKind: "video",
    mime: "video/mp4",
    url: "http://dhpmedia.localhost/7",
    extension: "mp4",
  },
};

describe("MediaViewer lifecycle", () => {
  const pause = vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
  const load = vi.spyOn(HTMLMediaElement.prototype, "load").mockImplementation(() => {});
  const removeAttribute = vi.spyOn(HTMLMediaElement.prototype, "removeAttribute");

  beforeEach(() => {
    pause.mockClear();
    load.mockClear();
    removeAttribute.mockClear();
  });

  afterEach(() => cleanup());

  it("releases the media source when unmounted", () => {
    const { unmount } = render(
      <I18nProvider>
        <MediaViewer preview={preview} />
      </I18nProvider>,
    );

    unmount();

    expect(pause).toHaveBeenCalled();
    expect(removeAttribute).toHaveBeenCalledWith("src");
    expect(load).toHaveBeenCalled();
  });

  it("releases the previous source when the file changes", () => {
    const { rerender } = render(
      <I18nProvider>
        <MediaViewer preview={preview} />
      </I18nProvider>,
    );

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
    rerender(
      <I18nProvider>
        <MediaViewer preview={next} />
      </I18nProvider>,
    );

    expect(removeAttribute).toHaveBeenCalledWith("src");
    expect(load).toHaveBeenCalled();
  });
});
