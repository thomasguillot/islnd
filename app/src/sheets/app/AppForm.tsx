import { Button } from "@islnd/glass";
import { useLayoutEffect, useRef, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import type { App, BlockLists, Failure } from "../../bindings";
import { Field } from "../../controls/Field";
import { Switch } from "../../controls/Switch";
import { FailureText } from "../../FailureText";
import type { Address } from "../../hooks/useAddress";
import type { AppDraft } from "../../hooks/useAppDraft";
import { useSlow } from "../../hooks/useSlow";
import { useSteadyPress } from "../../hooks/useSteadyPress";
import type { Work } from "../../hooks/useWork";
import { Scroller } from "../Scroller";
import { AddressField } from "./AddressField";
import { AppFacts } from "./AppFacts";
import { AppIcon } from "./AppIcon";
import { placeOf } from "./failures";
import { formatDay } from "./format";
import { OpenSettings } from "./OpenSettings";

const longestName = 64;
const notAnAddress: Failure = { code: "address_invalid", detail: null };

type Props = {
  app: App | null;
  /** Nothing is filled in yet, so it starts with the address. */
  isEmpty: boolean;
  blockLists: BlockLists;
  draft: AppDraft;
  address: Address;
  work: Work;
  /** Making the app waits for the site, which can be called off. */
  isWaiting: boolean;
  /** While the icon's own sheet is open, its buttons lie where the ones here do. */
  isPicking: boolean;
  onChangeIcon: () => void;
  onCancel: () => void;
  onUnchanged: () => void;
  onClear: () => void;
  onDelete: () => void;
};

/** The settings of an app, or of the app that is about to be made. */
export function AppForm({
  app,
  isEmpty,
  blockLists,
  draft,
  address,
  work,
  isWaiting,
  isPicking,
  onChangeIcon,
  onCancel,
  onUnchanged,
  onClear,
  onDelete,
}: Props) {
  const { t, i18n } = useTranslation();
  const { updated } = blockLists;
  const form = useRef<HTMLFormElement>(null);
  const { isBusy, failure } = work;
  const isMeant = useSteadyPress(`${isPicking} ${isWaiting}`);
  const isSlow = useSlow(Boolean(draft.looked?.isLooking));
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

  function submit(event: MouseEvent) {
    if (!isMeant(event)) return;
    if (app && !draft.hasChanges) return onUnchanged();
    if (!app && !address.isAddress) return refuse();
    if (!app && !isBusy) address.settle();
    work.press(event);
  }

  function refuse() {
    address.refuse();
    form.current!.querySelector<HTMLElement>("[role=combobox]")!.focus();
  }

  function settle(at: string, how: "return" | "other") {
    if (isBusy) return;
    if (at !== draft.address) work.forgetFailure();
    address.settle(at, how);
  }

  const nameField = (
    <Field
      key="name"
      label={t("sheet.name")}
      value={draft.name}
      failure={at("name")}
      placeholder={draft.standIn}
      maxLength={longestName}
      readOnly={isBusy}
      data-autofocus={!isEmpty || undefined}
      onChange={(name) => edit({ name })}
    />
  );
  const addressField = app ? (
    <Field
      key="address"
      label={t("sheet.address")}
      value={draft.address}
      failure={at("address") ?? draft.looked?.failure}
      inputMode="url"
      readOnly={isBusy}
      onChange={(address) => edit({ address })}
    />
  ) : (
    <AddressField
      key="address"
      address={draft.address}
      failure={at("address") ?? (address.isRefused ? notAnAddress : draft.looked?.failure)}
      note={isSlow ? t("site.looking", { host: draft.host }) : draft.looked?.isUnreached ? t("sheet.unreached") : ""}
      isBusy={isBusy}
      isFirst={isEmpty}
      isSettled={address.isSettled}
      onChange={(address) => edit({ address })}
      onSettle={settle}
      onRefuse={refuse}
    />
  );

  const verb = app ? (work.mustQuit ? "sheet.quitAndSave" : "sheet.save") : "sheet.make";
  const working = app ? "sheet.saving" : "sheet.making";

  return (
    <form ref={form} noValidate aria-busy={isBusy} onSubmit={(event) => event.preventDefault()}>
      <Scroller className="sheet-body">
        <div className="icon-side">
          <AppIcon draft={draft} />
          <Button isSmall aria-disabled={isBusy} onClick={() => !isBusy && onChangeIcon()}>
            {t("sheet.changeIcon")}
          </Button>
          {at("icon") && <FailureText failure={failure!} />}
        </div>
        <div className="fields">
          {isEmpty ? [addressField, nameField] : [nameField, addressField]}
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
              hint={
                updated === null
                  ? t("switches.blockingHintSoon")
                  : t(blockLists.failing ? "switches.blockingHintOld" : "switches.blockingHint", {
                      date: formatDay(updated, i18n.language),
                    })
              }
              isOn={draft.blocking}
              isBusy={isBusy}
              onChange={(blocking) => edit({ blocking })}
            />
            <Switch
              label={t("switches.rejectCookies")}
              hint={t("switches.rejectCookiesHint")}
              isOn={draft.rejectCookies}
              isBusy={isBusy}
              onChange={(rejectCookies) => edit({ rejectCookies })}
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
      </Scroller>
      {app && (
        <p className="for-screen-readers" role="status">
          {isRefused && t("switches.notificationsRefused")}
        </p>
      )}
      {at("form") && <FailureText failure={failure!} />}
      <div className="actions">
        {app && (
          <Button
            kind="delete"
            className="is-apart"
            aria-disabled={isBusy}
            onClick={() => !isBusy && onDelete()}
          >
            {t("sheet.delete")}
          </Button>
        )}
        <Button
          aria-disabled={isBusy && !isWaiting}
          // Or the address loses focus, which counts as done typing and asks its site.
          onMouseDown={(event) => event.preventDefault()}
          onClick={(event) => (isWaiting || (!isBusy && isMeant(event))) && onCancel()}
        >
          {t("actions.cancel")}
        </Button>
        <Button
          type="submit"
          kind="main"
          aria-disabled={isBusy}
          onClick={submit}
        >
          {t(isBusy ? working : verb)}
        </Button>
      </div>
    </form>
  );
}
