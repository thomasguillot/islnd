import { useLayoutEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { openNotificationSettings, type Failure } from "../../bindings";
import { FailureText } from "../../FailureText";

export function OpenSettings({ id, isBusy }: { id: string; isBusy: boolean }) {
  const { t } = useTranslation();
  const [failure, setFailure] = useState<Failure | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const action = box.current!;
    const control = action.closest(".switch-row")!.querySelector("input")!;
    return () => {
      if (action.contains(document.activeElement)) control.focus();
    };
  }, []);
  function open() {
    if (isBusy) return;
    setFailure(null);
    openNotificationSettings(id).catch(setFailure);
  }
  return (
    <div ref={box} className="switch-action">
      <button
        type="button"
        className="button is-small"
        tabIndex={0}
        aria-label={t("switches.openSettingsName")}
        aria-disabled={isBusy}
        onClick={open}
      >
        {t("switches.openSettings")}
      </button>
      {failure && <FailureText failure={failure} />}
    </div>
  );
}
