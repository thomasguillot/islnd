export type PictureErrorCode = "unsupported" | "unreadable" | "too-large";

export class PictureError extends Error {
  override name = "PictureError";

  constructor(readonly code: PictureErrorCode) {
    super(`The picture is ${code}.`);
  }
}

export async function asPictureError<Result>(work: () => Promise<Result>): Promise<Result> {
  try {
    return await work();
  } catch (error) {
    throw error instanceof PictureError ? error : new PictureError("unreadable");
  }
}
