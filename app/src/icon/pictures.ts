import { preparePicture, type PreparedPicture } from "@islnd/ui";
import { readPicture, type ErrorCode, type Failure } from "../bindings";

// The most any kind may have, which is ICNS. The maker knows the limits of the others.
const largestFile = 10 * 1024 * 1024;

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

/** Has a file read by the maker, so that the page never decodes one that isn't a plain bitmap. */
export async function readFile(file: Blob): Promise<string> {
  if (file.size > largestFile) throw { code: "picture_too_large", detail: null } satisfies Failure;
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
  return readPicture(dataUrl.slice(dataUrl.indexOf(",") + 1));
}
