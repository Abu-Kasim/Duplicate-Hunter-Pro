const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB", "PB"] as const;

/**
 * Formats a byte count with binary units (1 KB = 1024 B).
 * Returns an em dash for invalid input instead of misleading numbers.
 */
export function formatBytes(bytes: number, locale = "en"): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes === 0) return "0 B";

  const exponent = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    BYTE_UNITS.length - 1,
  );
  const value = bytes / 1024 ** exponent;
  const formatted = new Intl.NumberFormat(locale, {
    maximumFractionDigits: value >= 100 ? 0 : 1,
  }).format(value);

  return `${formatted} ${BYTE_UNITS[exponent]}`;
}

/** Locale-aware integer formatting for counters. */
export function formatCount(value: number, locale = "en"): string {
  return new Intl.NumberFormat(locale).format(value);
}

/** Formats a UTC unix timestamp (seconds) for display. */
export function formatTimestamp(seconds: number, locale = "en"): string {
  const tag = locale === "ar" ? "ar" : "en-GB";
  return new Date(seconds * 1000).toLocaleString(tag, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}
