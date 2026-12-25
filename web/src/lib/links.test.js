import { describe, expect, it } from "vitest";
import { droppedTorrents, extractLinks, linkToOffer, MAX_BATCH } from "./links";

describe("extractLinks", () => {
  it("reads one link per line, once each", () => {
    expect(extractLinks("https://a.example/1.zip\r\nhttps://a.example/2.zip\nhttps://a.example/1.zip\n")).toEqual([
      "https://a.example/1.zip",
      "https://a.example/2.zip",
    ]);
  });
  it("finds links and magnets inside prose", () => {
    expect(extractLinks("See https://a.example/x.iso, then magnet:?xt=urn:btih:abc.")).toEqual([
      "https://a.example/x.iso",
      "magnet:?xt=urn:btih:abc",
    ]);
  });
  it("ignores plain words and unsafe schemes", () => {
    expect(extractLinks("lofi hip hop javascript:alert(1) file:///etc/passwd")).toEqual([]);
    expect(extractLinks(null)).toEqual([]);
  });
  it("is bounded", () => {
    const many = Array.from({ length: MAX_BATCH + 5 }, (_, i) => `https://a.example/${i}`).join("\n");
    expect(extractLinks(many)).toHaveLength(MAX_BATCH);
  });
});

describe("linkToOffer", () => {
  const idle = { current: "", lastOffered: "" };
  it("offers a newly copied link", () => {
    expect(linkToOffer(" https://a.example/x.zip ", idle)).toBe("https://a.example/x.zip");
  });
  it("stays quiet for text, repeats, and while something is typed", () => {
    expect(linkToOffer("my password", idle)).toBeNull();
    expect(linkToOffer("https://a.example/x", { ...idle, lastOffered: "https://a.example/x" })).toBeNull();
    expect(linkToOffer("https://a.example/x", { ...idle, current: "lofi" })).toBeNull();
  });
});

it("keeps only torrent files from a drop", () => {
  expect(droppedTorrents(["/a/b.torrent", "/a/c.TORRENT", "/a/d.txt"])).toEqual(["/a/b.torrent", "/a/c.TORRENT"]);
  expect(droppedTorrents(undefined)).toEqual([]);
});
