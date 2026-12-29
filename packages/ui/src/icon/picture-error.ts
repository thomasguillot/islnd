export type PictureErrorCode = "unsupported" | "unreadable" | "too-large";

export class PictureError extends Error {
  override name = "PictureError";

  constructor(
    readonly code: PictureErrorCode,
    options?: ErrorOptions,
  ) {
    super(`The picture is ${code}.`, options);
  }
}

export async function asPictureError<Result>(work: () => Promise<Result>): Promise<Result> {
  try {
    return await work();
  } catch (error) {
    throw error instanceof PictureError ? error : new PictureError("unreadable", { cause: error });
  }
}
