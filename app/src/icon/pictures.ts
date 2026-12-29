import { preparePicture, type PreparedPicture } from "@islnd/ui";
import type { ErrorCode, Failure } from "../bindings";

const codes: Record<string, ErrorCode> = {
  unsupported: "picture_unsupported",
  unreadable: "picture_unsupported",
  "too-large": "picture_too_large",
};

function toFailure(error: unknown): Failure {
  const { code = "", message, detail } = error as { code?: string; message?: string; detail?: string | null };
  if (codes[code]) return { code: codes[code], detail: message ?? null };
  return { code: (code || "unexpected") as ErrorCode, detail: detail ?? message ?? null };
}

/** Makes a picture ready for an icon. What goes wrong is thrown as a `Failure`. */
export async function readyPicture(get: () => Promise<string | null>): Promise<PreparedPicture | null> {
  try {
    const dataUrl = await get();
    return dataUrl === null ? null : await preparePicture(dataUrl);
  } catch (error) {
    throw toFailure(error);
  }
}

export function readFile(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}
