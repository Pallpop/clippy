export type ContentType = "text" | "link" | "html" | "image";

export interface ClipboardItem {
  id: string;
  contentType: ContentType;
  plainText: string | null;
  htmlContent: string | null;
  createdAt: number; // epoch ms
  sizeBytes: number;
}

export interface Settings {
  hotkey: string;
  maxRetentionDays: number;
  maxStorageMb: number;
  pollingIntervalMs: number;
  maxItems: number;
  theme: string;
}

/** Highlighted match ranges from Fuse.js (`includeMatches`). */
export interface FuseMatch {
  indices: [number, number][];
}
