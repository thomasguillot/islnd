import { solid, TextField, useQuery } from "@islnd/glass/page";
import type { ComponentProps } from "react";
import { demo } from "../lib/demo";

const Field = (props: ComponentProps<typeof TextField>) => (
  <TextField {...props} white={useQuery(solid) ? 1 : 0.7} autoComplete="off" autoCorrect="off" spellCheck={false} />
);

export const AddressField = () => (
  <Field id="address" defaultValue={demo.host} autoCapitalize="off" inputMode="url" aria-describedby="address-hint" />
);

export const NameField = () => <Field id="app-name" defaultValue={demo.name} maxLength={24} />;
