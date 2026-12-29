import { useLayoutEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { App } from "../../bindings";
import { Field } from "../../controls/Field";
import { Switch } from "../../controls/Switch";
import { FailureText } from "../../FailureText";
import type { AppDraft } from "../../hooks/useAppDraft";
import type { Work } from "../../hooks/useWork";
import { AppFacts } from "./AppFacts";
import { AppIcon } from "./AppIcon";
import { placeOf } from "./failures";
import { OpenSettings } from "./OpenSettings";

const longestName = 64;

type Props = {
  app: App | null;
  draft: AppDraft;
  work: Work;
  /** After picking an icon, focus goes back to where that started. */
  focusOnIcon: boolean;
  onChangeIcon: () => void;
  onCancel: () => void;
  onUnchanged: () => void;
  onClear: () => void;
  onDelete: () => void;
};

/** The settings of an app, or of the app that is about to be made. */
export function AppForm({ app, draft, work, focusOnIcon, onChangeIcon, onCancel, onUnchanged, onClear, onDelete }: Props) {
  const { t } = useTranslation();
  const form = useRef<HTMLFormElement>(null);
  const { isBusy, failure } = work;
  const place = failure && placeOf(failure);
  const at = (wanted: ReturnType<typeof placeOf>) => (place === wanted ? failure : null);
  const isRefused = app !== null && app.notificationsRefused && draft.notifications;
  const unseen = t("switches.notDetected");

  useLayoutEffect(() => {
    form.current!.querySelector<HTMLElement>("[data-autofocus]")!.focus();
  }, []);

  const shownFailure = useRef(failure);
  useLayoutEffect(() => {
    if (failure === shownFailure.current) return;
    shownFailure.current = failure;
    if (failure) form.current!.querySelector<HTMLElement>("[aria-invalid]")?.focus();
  }, [failure]);

  function edit(more: Parameters<AppDraft["edit"]>[0]) {
    if (isBusy) return;
    work.forgetFailure();
    draft.edit(more);
  }

  const verb = app ? (work.mustQuit ? "sheet.quitAndSave" : "sheet.save") : "sheet.make";
  const working = app ? "sheet.saving" : "sheet.making";

  return (
    <form ref={form} noValidate aria-busy={isBusy} onSubmit={(event) => event.preventDefault()}>
      <div className="sheet-body">
        <div className="icon-side">
          <AppIcon draft={draft} />
          <button
            type="button"
            className="button is-small"
            tabIndex={0}
            data-autofocus={focusOnIcon || undefined}
            aria-disabled={isBusy}
            onClick={() => !isBusy && onChangeIcon()}
          >
            {t("sheet.changeIcon")}
          </button>
          {at("icon") && <FailureText failure={failure!} />}
        </div>
        <div className="fields">
          <Field
            label={t("sheet.name")}
            value={draft.name}
            failure={at("name")}
            placeholder={draft.host}
            maxLength={longestName}
            readOnly={isBusy}
            data-autofocus={!focusOnIcon || undefined}
            onChange={(name) => edit({ name })}
          />
          <Field
            label={t("sheet.address")}
            value={draft.address}
            failure={at("address") ?? draft.looked?.failure}
            inputMode="url"
            readOnly={isBusy}
            onChange={(address) => edit({ address })}
            onBlur={() => draft.lookUp(draft.address)}
          />
          {app?.open && draft.changesLooks && <p className="note">{t("sheet.isOpen", { name: app.name })}</p>}
          <div className="switches">
            <Switch
              label={t("switches.toolbar")}
              hint={t("switches.toolbarHint")}
              isOn={draft.toolbar}
              isBusy={isBusy}
              onChange={(toolbar) => edit({ toolbar })}
            />
            <Switch
              label={t("switches.tabs")}
              hint={t("switches.tabsHint")}
              isOn={draft.tabs}
              isBusy={isBusy}
              onChange={(tabs) => edit({ tabs })}
            />
            <Switch
              label={t("switches.blocking")}
              hint={t("switches.blockingHint")}
              isOn={draft.blocking}
              isBusy={isBusy}
              onChange={(blocking) => edit({ blocking })}
            />
            <Switch
              label={t("switches.notifications")}
              hint={
                !draft.works("notifications")
                  ? unseen
                  : t(isRefused ? "switches.notificationsRefused" : "switches.notificationsHint")
              }
              isOn={draft.notifications}
              isDisabled={!draft.works("notifications")}
              isBusy={isBusy}
              onChange={(notifications) => edit({ notifications })}
              action={isRefused && <OpenSettings id={app.id} isBusy={isBusy} />}
            />
            <Switch
              label={t("switches.unreadCount")}
              hint={draft.works("unreadCount") ? t("switches.unreadCountHint") : unseen}
              isOn={draft.unreadCount}
              isDisabled={!draft.works("unreadCount")}
              isBusy={isBusy}
              onChange={(unreadCount) => edit({ unreadCount })}
            />
          </div>
          {app && <AppFacts app={app} about={draft.about} isBusy={isBusy} onClear={onClear} />}
        </div>
      </div>
      {app && (
        <p className="for-screen-readers" role="status">
          {isRefused && t("switches.notificationsRefused")}
        </p>
      )}
      {at("form") && <FailureText failure={failure!} />}
      <div className="actions">
        {app && (
          <button
            type="button"
            className="button is-delete is-plain"
            tabIndex={0}
            aria-disabled={isBusy}
            onClick={() => !isBusy && onDelete()}
          >
            {t("sheet.delete")}
          </button>
        )}
        <button
          type="button"
          className="button"
          tabIndex={0}
          aria-disabled={isBusy}
          onClick={() => !isBusy && onCancel()}
        >
          {t("actions.cancel")}
        </button>
        <button
          type="submit"
          className="button is-main"
          tabIndex={0}
          aria-disabled={isBusy}
          onClick={app && !draft.hasChanges ? onUnchanged : work.press}
        >
          {t(isBusy ? working : verb)}
        </button>
      </div>
    </form>
  );
}
