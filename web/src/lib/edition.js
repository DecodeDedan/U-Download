/**
 * Which app this is. The native side sets it before the page loads (see
 * `open_main_window` in src/lib.rs).
 *
 * "play" is the Google Play edition: direct file links only. Search, video
 * options, trimming and self-updates do not exist there.
 */
export const filesOnly = typeof window !== "undefined" && window.__UDL_EDITION__ === "play";
