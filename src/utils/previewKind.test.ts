import { describe, expect, it } from "vitest";
import { viewerKindFor } from "./previewKind";

describe("viewerKindFor", () => {
  it("maps each preview payload to one viewer", () => {
    expect(viewerKindFor({ kind: "image", mime: "image/png", dataBase64: "AA" })).toBe("image");
    expect(viewerKindFor({ kind: "text", content: "x", truncated: false })).toBe("text");
    expect(
      viewerKindFor({
        kind: "media",
        mediaKind: "video",
        mime: "video/mp4",
        url: "http://dhpmedia.localhost/1",
        extension: "mp4",
      }),
    ).toBe("media-video");
    expect(
      viewerKindFor({
        kind: "media",
        mediaKind: "audio",
        mime: "audio/mpeg",
        url: "http://dhpmedia.localhost/2",
        extension: "mp3",
      }),
    ).toBe("media-audio");
    expect(viewerKindFor({ kind: "unsupported", extension: "exe" })).toBe("unsupported");
    expect(viewerKindFor({ kind: "missing" })).toBe("error");
    expect(viewerKindFor({ kind: "corrupted", message: "bad" })).toBe("error");
  });
});
