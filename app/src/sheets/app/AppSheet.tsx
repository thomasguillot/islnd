import { Pane } from "@islnd/glass";
import type { Preset } from "@islnd/ui";
import { lazy, Suspense, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { shorten } from "../../address";
import { changeApp, makeApp, type App, type BlockLists, type IconSet } from "../../bindings";
import { useAddress } from "../../hooks/useAddress";
import { useAnswer } from "../../hooks/useAnswer";
import { useAppDraft } from "../../hooks/useAppDraft";
import { useWork } from "../../hooks/useWork";
import type { IconChoice } from "../../icon/choice";
import { ClearSheet } from "../ClearSheet";
import { DeleteSheet } from "../DeleteSheet";
import { DiscardSheet } from "../DiscardSheet";
import { AppForm } from "./AppForm";

const IconSheet = lazy(() => import("./IconSheet"));

type Props = {
  /** The app to change, or null to make one. */
  app: App | null;
  preset: Preset | null;
  iconSet: IconSet;
  blockLists: BlockLists;
  refresh: () => Promise<void>;
  /** Kept up to date with whether closing the sheet now would lose something. */
  holds?: RefObject<boolean>;
  onDone: (id: string, hasQuit: boolean) => void;
  onDeleted: (app: App, leftovers: string[]) => void;
  onClose: (hasQuit: boolean) => void;
};

export function AppSheet({ app, preset, iconSet, blockLists, refresh, holds, onDone, onDeleted, onClose }: Props) {
  const { t } = useTranslation();
  const [isPicking, setPicking] = useState(false);
  const [question, setQuestion] = useState<"discard" | "clear" | "delete" | null>(null);
  const draft = useAppDraft(app, preset, iconSet);
  const address = useAddress(draft);
  const answer = useAnswer(draft.site);
  const latest = useRef(draft);

  useLayoutEffect(() => {
    latest.current = draft;
  }, [draft]);

  const work = useWork({
    id: app?.id ?? "",
    isOpen: Boolean(app?.open) && draft.changesLooks,
    isRunning: Boolean(app?.open),
    step: app ? undefined : String(address.returns),
    change: async (hasQuit) => {
      if (draft.needsSite && !(await answer.wait())) return;
      const wanted = await latest.current.toSend();
      draft.site.stop();
      try {
        const { id } = app ? await changeApp(app.id, wanted) : await makeApp(wanted);
        await refresh();
        onDone(id, hasQuit);
      } catch (error) {
        await refresh();
        throw error;
      }
    },
  });

  const wouldLose = draft.hasChanges || (!app && draft.address !== shorten(preset?.url ?? ""));

  const isHeld = wouldLose || work.isBusy || isPicking || question !== null;
  useLayoutEffect(() => {
    if (!holds) return;
    holds.current = isHeld;
    return () => void (holds.current = false);
  }, [holds, isHeld]);

  const close = () => onClose(work.hasQuit);

  function leave() {
    if (answer.isWaiting) answer.callOff();
    else if (wouldLose) setQuestion("discard");
    else close();
  }

  function pickIcon(choice: IconChoice) {
    work.forgetFailure();
    draft.pickIcon(choice);
  }

  return (
    <Pane
      className="sheet is-app"
      aria-label={app ? t("sheet.settings", { name: app.name }) : t("sheet.newApp")}
      canClose={!work.isBusy || answer.isWaiting}
      onClose={leave}
    >
      <AppForm
        app={app}
        isEmpty={!app && !preset}
        blockLists={blockLists}
        draft={draft}
        address={address}
        work={work}
        isWaiting={answer.isWaiting}
        isPicking={isPicking}
        onChangeIcon={() => setPicking(true)}
        onCancel={leave}
        onUnchanged={close}
        onClear={() => setQuestion("clear")}
        onDelete={() => setQuestion("delete")}
      />
      {isPicking && (
        <Suspense>
          <IconSheet draft={draft} onSave={pickIcon} onClose={() => setPicking(false)} />
        </Suspense>
      )}
      {question === "discard" && <DiscardSheet onDiscard={close} onClose={() => setQuestion(null)} />}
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
