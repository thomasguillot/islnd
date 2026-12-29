export type PictureErrorCode = "unsupported" | "unreadable" | "too-large";

export class PictureError extends Error {
  override name = "PictureError";

  constructor(readonly code: PictureErrorCode) {
    super(`The picture is ${code}.`);
  }
}
