import { Button, Pane } from "@islnd/glass";
import picture from "@islnd/ui/islnd.svg";
import { useId, useLayoutEffect } from "react";
import { useTranslation } from "react-i18next";
import type { UpdateProgress } from "../bindings";
import { FailureText } from "../FailureText";
import { useSteadyPress } from "../hooks/useSteadyPress";
import { wasMoved, type UpdateState, type UpdateWork } from "../hooks/useUpdate";
import { Tile } from "../grid/Tile";
import { formatSize } from "./app/format";
import { ReleaseNotes } from "./ReleaseNotes";
import { Scroller } from "./Scroller";

type Offer = Extract<UpdateState, { found: unknown }>;

function Download({ progress }: { progress: UpdateProgress | null }) {
  const { t, i18n } = useTranslation();
  const size = (bytes: number) => formatSize(bytes, i18n.language);
  const { received = 0, total = null } = progress ?? {};
  return (
    <div className="download">
      <progress aria-label={t("update.downloading")} max={total || 1} value={total ? received : 0} />
      <p>
        {!progress && t("update.downloading")}
        {progress && (total ? t("update.progress", { received: size(received), total: size(total) }) : size(received))}
      </p>
    </div>
  );
}

function Actions({ state, work }: { state: Offer; work: UpdateWork }) {
  const { t } = useTranslation();
  const { step, found } = state;
  const isMeant = useSteadyPress(step, true);
  const main = { kind: "main", "data-autofocus": true } as const;
  const later = <Button onClick={work.close}>{t("update.later")}</Button>;

  if (step === "available") {
    return (
      <>
        <Button className="is-apart" onClick={(event) => isMeant(event) && work.skip(found)}>{t("update.skip")}</Button>
        {later}
        <Button {...main} onClick={(event) => isMeant(event) && void work.download(found)}>{t("update.download")}</Button>
      </>
    );
  }
  if (step === "downloading") {
    return <Button data-autofocus onClick={(event) => isMeant(event) && work.cancel(found)}>{t("actions.cancel")}</Button>;
  }
  if (wasMoved(state)) return <Button data-autofocus onClick={work.close}>{t("actions.close")}</Button>;
  if (step === "failed") {
    const tryAgain = () => void (state.tried === "install" ? work.install(found) : work.download(found));
    return (
      <>
        {later}
        <Button {...main} onClick={(event) => isMeant(event) && tryAgain()}>{t("actions.tryAgain")}</Button>
      </>
    );
  }
  const isBusy = step === "installing";
  return (
    <>
      <Button aria-disabled={isBusy} onClick={work.close}>{t("update.later")}</Button>
      <Button {...main} aria-disabled={isBusy} onClick={(event) => !isBusy && isMeant(event) && void work.install(found)}>
        {t(isBusy ? "update.installing" : "update.install")}
      </Button>
    </>
  );
}

function OfferParts({ state, work, titleId }: { state: Offer; work: UpdateWork; titleId: string }) {
  const { t } = useTranslation();
  const { step, found } = state;
  const isInstallable = step === "installing" || (step === "ready" && !state.isUnsaved);
  return (
    <>
      <div className="update-head">
        <Tile picture={picture} set="default" />
        <div>
          <h2 id={titleId}>{t("update.title")}</h2>
          <p>{t("update.text", { version: found.version, current: found.current })}</p>
        </div>
      </div>
      <Scroller className="sheet-all" label={t("update.notes")}>
        <ReleaseNotes notes={found.notes} />
      </Scroller>
      <div className="update-foot">
        <div role="status">
          {isInstallable && (
            <p>
              {t("update.ready")} {found.needsPassword && t("update.password")}
            </p>
          )}
        </div>
        {step === "downloading" && <Download progress={state.progress} />}
        {step === "ready" && state.isUnsaved && <p className="failure" role="alert">{t("update.unsaved")}</p>}
        {step === "failed" && <FailureText failure={state.failure} />}
        <div className="actions" aria-busy={step === "installing"}>
          <Actions key={step === "installing" ? "ready" : step} state={state} work={work} />
        </div>
      </div>
    </>
  );
}

function AnswerParts({ state, work, titleId }: { state: Exclude<UpdateState, Offer>; work: UpdateWork; titleId: string }) {
  const { t } = useTranslation();
  const { step } = state;
  return (
    <Scroller className="sheet-all">
      <div className="sheet-head">
        <h2 id={titleId}>{t(`update.${step}`)}</h2>
      </div>
      {step === "current" && <p>{t("update.currentText", { version: state.current })}</p>}
      {step === "notChecked" && <FailureText failure={state.failure} />}
      <div className="actions" aria-busy={step === "checking"}>
        <Button data-autofocus onClick={work.close}>{t(step === "checking" ? "actions.cancel" : "actions.close")}</Button>
        {step === "notChecked" && <Button kind="main" onClick={work.ask}>{t("actions.tryAgain")}</Button>}
      </div>
    </Scroller>
  );
}

/** One pane for every step, so that focus goes back to where it was before the first. */
export function UpdateSheet({ state, work }: { state: UpdateState; work: UpdateWork }) {
  const titleId = useId();
  const { step } = state;

  // The button that had focus is gone with the last step.
  useLayoutEffect(() => {
    const pane = document.getElementById(titleId)!.closest(".glass-pane")!;
    if (!pane.contains(document.activeElement)) pane.querySelector<HTMLElement>("[data-autofocus]")?.focus();
  }, [step]);

  return (
    <Pane
      className={"found" in state ? "sheet is-update" : "sheet"}
      aria-labelledby={titleId}
      canClose={step !== "installing"}
      onClose={work.close}
    >
      {"found" in state ? (
        <OfferParts state={state} work={work} titleId={titleId} />
      ) : (
        <AnswerParts state={state} work={work} titleId={titleId} />
      )}
    </Pane>
  );
}
