const LINK = /^(https?:\/\/|ftp:\/\/|sftp:\/\/|magnet:\?)\S+$/i;
/** Most links one paste may queue; more is almost certainly the wrong clipboard. */
export const MAX_BATCH = 100;

/** Every distinct link in pasted text, in order. Words around them are ignored. */
export function extractLinks(text) {
  const links = String(text ?? "")
    .split(/[\s<>"]+/)
    .map((word) => word.replace(/[),.;]+$/, ""))
    .filter((word) => LINK.test(word));
  return [...new Set(links)].slice(0, MAX_BATCH);
}

/** The link to offer from the clipboard, or null when it is not one plain link. */
export function linkToOffer(clipboard, { current, lastOffered }) {
  const text = String(clipboard ?? "").trim();
  if (!LINK.test(text) || text === lastOffered || current.trim()) return null;
  return text;
}

export const droppedTorrents = (paths) => (paths ?? []).filter((p) => /\.torrent$/i.test(p));
