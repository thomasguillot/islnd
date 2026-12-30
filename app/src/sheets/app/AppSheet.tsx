import { Pane } from "@islnd/glass";
import type { Preset } from "@islnd/ui";
import { lazy, Suspense, useState } from "react";
import { useTranslation } from "react-i18next";
import { shorten } from "../../address";
import { changeApp, makeApp, type App, type BlockLists, type IconSet } from "../../bindings";
import { useAppDraft } from "../../hooks/useAppDraft";
import { useWork } from "../../hooks/useWork";
import type { IconChoice } from "../../icon/choice";
import { ClearSheet } from "../ClearSheet";
import { DeleteSheet } from "../DeleteSheet";
import { DiscardSheet } from "../DiscardSheet";
import { Scroller } from "../Scroller";
import { AddressStep } from "./AddressStep";
import { AppForm } from "./AppForm";

const IconPicker = lazy(() => import("./IconPicker"));

type Props = {
  /** The app to change, or null to make one. */
  app: App | null;
  preset: Preset | null;
  iconSet: IconSet;
  blockLists: BlockLists;
  refresh: () => Promise<void>;
  onDone: (id: string) => void;
  onDeleted: (app: App, leftovers: string[]) => void;
  onClose: () => void;
};

export function AppSheet({ app, preset, iconSet, blockLists, refresh, onDone, onDeleted, onClose }: Props) {
  const { t } = useTranslation();
  const [page, setPage] = useState<"address" | "form" | "icon">(app || preset ? "form" : "address");
  const [wasPicking, setWasPicking] = useState(false);
  const [question, setQuestion] = useState<"discard" | "clear" | "delete" | null>(null);
  const draft = useAppDraft(app, preset, iconSet);

  const work = useWork({
    id: app?.id ?? "",
    isOpen: Boolean(app?.open) && draft.changesLooks,
    isRunning: Boolean(app?.open),
    step: app ? undefined : page === "address" ? "address" : "form",
    change: async () => {
      const wanted = await draft.toSend();
      draft.site.stop();
      try {
        const { id } = app ? await changeApp(app.id, wanted) : await makeApp(wanted);
        await refresh();
        onDone(id);
      } catch (error) {
        await refresh();
        throw error;
      }
    },
  });

  const wouldLose = draft.hasChanges || (!app && draft.address !== shorten(preset?.url ?? ""));
  const leave = () => (wouldLose ? setQuestion("discard") : onClose());

  function start(address: string) {
    draft.edit({ address });
    draft.lookUp(address);
    setPage("form");
  }

  function pickIcon(choice: IconChoice) {
    work.forgetFailure();
    draft.pickIcon(choice);
  }

  function closePicker() {
    setWasPicking(true);
    setPage("form");
  }

  return (
    <Pane
      className={page === "address" ? "sheet is-address" : "sheet is-app"}
      aria-label={app ? t("sheet.settings", { name: app.name }) : t("sheet.newApp")}
      canClose={!work.isBusy}
      onClose={page === "icon" ? closePicker : leave}
    >
      {page === "address" && (
        <Scroller className="sheet-all">
          <AddressStep
            address={draft.address}
            onChange={(address) => draft.edit({ address })}
            onStart={start}
            onCancel={leave}
          />
        </Scroller>
      )}
      {page === "form" && (
        <AppForm
          app={app}
          blockLists={blockLists}
          draft={draft}
          work={work}
          focusOnIcon={wasPicking}
          onChangeIcon={() => setPage("icon")}
          onCancel={leave}
          onUnchanged={onClose}
          onClear={() => setQuestion("clear")}
          onDelete={() => setQuestion("delete")}
        />
      )}
      {page === "icon" && (
        <Suspense>
          <IconPicker draft={draft} onPick={pickIcon} onBack={closePicker} />
        </Suspense>
      )}
      {question === "discard" && <DiscardSheet onDiscard={onClose} onClose={() => setQuestion(null)} />}
      {question === "clear" && app && (
        <ClearSheet
          app={app}
          iconSet={iconSet}
          onCleared={() => void draft.about.read()}
          onClose={() => setQuestion(null)}
        />
      )}
      {question === "delete" && app && (
        <DeleteSheet
          app={app}
          iconSet={iconSet}
          refresh={refresh}
          onDeleted={(leftovers) => onDeleted(app, leftovers)}
          onClose={() => setQuestion(null)}
        />
      )}
    </Pane>
  );
}
