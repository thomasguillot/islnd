import type { ErrorCode, Failure } from "../../bindings";

const places: Partial<Record<ErrorCode, "name" | "address" | "icon">> = {
  name_invalid: "name",
  name_taken: "name",
  address_invalid: "address",
  icon_invalid: "icon",
  picture_unsupported: "icon",
  picture_too_large: "icon",
  design_invalid: "icon",
  design_too_large: "icon",
};

/** The part of the form that a failure is about. */
export const placeOf = ({ code }: Failure) => places[code] ?? "form";
