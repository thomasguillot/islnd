import { presetPicture } from "@islnd/ui";
import { useId, useState, type FormEvent, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { readAddress, shorten, suggest } from "../../address";
import { Field } from "../../controls/Field";
import { Tile } from "../../grid/Tile";

type Props = {
  address: string;
  onChange: (address: string) => void;
  onStart: (address: string) => void;
  onCancel: () => void;
};

/** The first step of a new app: which site it is for. */
export function AddressStep({ address, onChange, onStart, onCancel }: Props) {
  const { t } = useTranslation();
  const listId = useId();
  const [active, setActive] = useState(-1);
  const [isRefused, setRefused] = useState(false);
  const found = suggest(address);
  const optionId = (index: number) => `${listId}-${index}`;

  function type(text: string) {
    setActive(-1);
    setRefused(false);
    onChange(text);
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    const isAddress = readAddress(address) !== null;
    const chosen = found[active] ?? (isAddress ? undefined : found[0]);
    if (chosen) onStart(shorten(chosen.url));
    else if (isAddress) onStart(address);
    else setRefused(true);
  }

  function onKeyDown(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || found.length === 0) return;
    event.preventDefault();
    setActive((at) => (at < 0 && step < 0 ? found.length - 1 : (at + step + found.length) % found.length));
  }

  return (
    <form noValidate onSubmit={submit}>
      <Field
        label={t("sheet.typeAddress")}
        value={address}
        failure={isRefused ? { code: "address_invalid", detail: null } : null}
        placeholder="example.com"
        inputMode="url"
        role="combobox"
        aria-expanded={found.length > 0}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={active < 0 ? undefined : optionId(active)}
        data-autofocus
        onChange={type}
        onKeyDown={onKeyDown}
      />
      <ul id={listId} className="suggestions" role="listbox" aria-label={t("sheet.suggestions")}>
        {found.map((preset, index) => (
          <li
            key={preset.slug}
            id={optionId(index)}
            role="option"
            aria-selected={index === active}
            onPointerDown={(event) => event.preventDefault()}
            onClick={() => onStart(shorten(preset.url))}
          >
            <Tile picture={presetPicture(preset)} />
            <b>{preset.name}</b> <span>{shorten(preset.url)}</span>
          </li>
        ))}
      </ul>
      <div className="actions">
        <button type="button" className="button" tabIndex={0} onClick={onCancel}>
          {t("actions.cancel")}
        </button>
        <button type="submit" className="button is-main" tabIndex={0}>
          {t("sheet.continue")}
        </button>
      </div>
    </form>
  );
}
