import { Button } from "@islnd/glass";
import { isCustomColor } from "@islnd/ui";
import { findSymbol } from "@islnd/ui/symbols";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState, type DragEvent, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { readAddress } from "../../address";
import { choosePicture, type Failure } from "../../bindings";
import type { AppDraft } from "../../hooks/useAppDraft";
import { letterFor, pickKind, type IconChoice, type IconKind } from "../../icon/choice";
import { readFile, readyPicture } from "../../icon/pictures";
import { Scroller } from "../Scroller";
import { AppIcon } from "./AppIcon";
import { ColorRow } from "./ColorRow";
import { KindRow } from "./KindRow";
import { LetterPanel } from "./LetterPanel";
import { PicturePanel } from "./PicturePanel";
import { SitePanel } from "./SitePanel";
import { SymbolPanel } from "./SymbolPanel";

type Props = { draft: AppDraft; onPick: (choice: IconChoice) => void; onCancel: () => void; onSave: () => void };

export function IconPicker({ draft, onPick, onCancel, onSave }: Props) {
  const { t } = useTranslation();
  const page = useRef<HTMLFormElement>(null);
  const [isTaking, setTaking] = useState(false);
  const [failure, setFailure] = useState<Failure | null>(null);
  const { choice, sources, icon } = draft;
  const latest = useRef(draft);
  const pictures = useRef(0);

  useLayoutEffect(() => {
    latest.current = draft;
  }, [draft]);

  useLayoutEffect(() => page.current!.querySelector<HTMLElement>("input:checked")!.focus(), []);

  function change(more: Partial<IconChoice>) {
    const next = { ...latest.current.choice, ...more };
    const path = next.symbol.path || findSymbol(next.symbol.name)?.path || "";
    onPick({ ...next, symbol: { ...next.symbol, path } });
    setFailure(null);
  }

  function pick(kind: IconKind) {
    change(pickKind(choice, kind, sources));
    const hasSite = sources.site || sources.kept?.kind === "site" || draft.looked;
    if (kind === "site" && !hasSite && readAddress(draft.address)) void draft.site.look(draft.address);
  }

  async function take(get: () => Promise<string | null>) {
    const request = ++pictures.current;
    setTaking(true);
    const { picked } = draft;
    const receive = (more: Partial<IconChoice>, problem: Failure | null = null) => {
      if (request !== pictures.current) return;
      const now = latest.current;
      // What was picked meanwhile counts more than a picture that comes late.
      const isWanted = now.picked === picked || now.choice.kind === "picture";
      change({ ...(isWanted && pickKind(now.choice, "picture", now.sources)), ...more });
      setFailure(problem);
    };
    try {
      const picture = await readyPicture(get);
      if (picture) receive({ picture });
    } catch (error) {
      receive({}, error as Failure);
    }
    if (request === pictures.current) setTaking(false);
  }

  function takeFile(event: { preventDefault(): void }, files: FileList | undefined) {
    const file = files?.[0];
    if (!file) return;
    event.preventDefault();
    void take(() => readFile(file));
  }

  const paste = useEffectEvent((event: ClipboardEvent) => takeFile(event, event.clipboardData?.files));

  useEffect(() => {
    // Without an answer to this, WebKit offers Paste only in text fields.
    const offerPaste = (event: Event) => event.preventDefault();
    document.addEventListener("beforepaste", offerPaste);
    document.addEventListener("paste", paste);
    return () => {
      document.removeEventListener("beforepaste", offerPaste);
      document.removeEventListener("paste", paste);
    };
  }, []);

  function onDragOver(event: DragEvent) {
    if (!event.dataTransfer.types.includes("Files")) return;
    event.preventDefault();
    event.stopPropagation();
    event.dataTransfer.dropEffect = "copy";
  }

  /** Return in the search is meant for the symbols. It must not save the one from before. */
  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Enter" && (event.target as HTMLInputElement).type === "search") event.preventDefault();
  }

  function save() {
    if (isTaking) return;
    const wrong = page.current!.querySelector<HTMLElement>("[aria-invalid]");
    if (!wrong) return onSave();
    wrong.focus();
    wrong.closest(".custom-color")?.scrollIntoView?.({ block: "nearest" });
  }

  return (
    <form
      ref={page}
      className="picker"
      noValidate
      onSubmit={(event) => event.preventDefault()}
      onKeyDown={onKeyDown}
      onDragOver={onDragOver}
      onDrop={(event) => takeFile(event, event.dataTransfer.files)}
    >
      <Scroller className="picker-body">
        <AppIcon draft={draft} />
        <div className="picker-choices">
          <KindRow draft={draft} onPick={pick} />
          {choice.kind === "site" && <SitePanel draft={draft} onFit={(siteFit) => change({ siteFit })} />}
          {choice.kind === "symbol" && (
            <SymbolPanel chosen={choice.symbol.name} onChoose={({ name, path }) => change({ symbol: { name, path } })} />
          )}
          {choice.kind === "letter" && (
            <LetterPanel letter={letterFor(choice, sources)} onChange={(letter) => change({ letter })} />
          )}
          {choice.kind === "picture" && (
            <PicturePanel
              picture={choice.picture}
              isKept={icon.from === "kept"}
              isTaking={isTaking}
              failure={failure}
              onChoose={() => void take(choosePicture)}
              onFit={(fit) => change({ picture: { ...choice.picture!, fit } })}
            />
          )}
          {(choice.kind === "symbol" || choice.kind === "letter") && (
            <ColorRow
              color={choice.color}
              custom={choice.custom}
              onChange={(color) => change({ color, ...(isCustomColor(color) && { custom: color }) })}
            />
          )}
        </div>
      </Scroller>
      <div className="actions">
        <Button onClick={onCancel}>{t("actions.cancel")}</Button>
        <Button type="submit" kind="main" aria-disabled={isTaking} onClick={save}>
          {t("sheet.save")}
        </Button>
      </div>
    </form>
  );
}
