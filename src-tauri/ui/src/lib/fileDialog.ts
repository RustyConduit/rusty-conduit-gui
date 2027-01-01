// Native open and save dialogs.
//
// `pickFile` is for files the app reads or writes: the backend shows the dialog and keeps the
// path. The two `choose` functions are only for settings that hold a path.

import { api, hasBackend } from "./api";
import type { PickedFile } from "./types";

export interface FileFilter {
  name: string;
  extensions: string[];
}

export interface DialogOptions {
  title: string;
  /** A file name or full path to start from. */
  defaultPath?: string;
  filters?: FileFilter[];
}

export interface PickOptions {
  title: string;
  /** The file name a save dialog starts with. */
  defaultName?: string;
  filters?: FileFilter[];
}

/** Asks for a file to read (`open`) or write (`save`). Resolves to its token, or `null` if cancelled. */
export const pickFile = (mode: "open" | "save", options: PickOptions): Promise<PickedFile | null> =>
  mode === "save" ? api.pickSaveFile(options) : api.pickOpenFile(options);

/** Asks where to save a file. Resolves to the full path, or `null` if cancelled. */
export async function chooseSavePath(options: DialogOptions): Promise<string | null> {
  if (!hasBackend()) return previewPath(options);
  const { save } = await import("@tauri-apps/plugin-dialog");
  return save({ ...options, canCreateDirectories: true });
}

/** Asks for one existing file. Resolves to the full path, or `null` if cancelled. */
export async function chooseOpenPath(options: DialogOptions): Promise<string | null> {
  if (!hasBackend()) return previewPath(options);
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ ...options, multiple: false, directory: false });
  return typeof picked === "string" ? picked : null;
}

/** The browser preview has no dialogs, so it picks a sample path. */
function previewPath(options: DialogOptions): string {
  const name = options.defaultPath?.split(/[\\/]/).pop() || "file";
  return `/Users/preview/Documents/${name}`;
}

/** Today's date as `YYYY-MM-DD`, for default file names. */
export function today(): string {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}
