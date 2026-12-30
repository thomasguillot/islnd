import { Button, Card } from "@islnd/glass";
import { useLayoutEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Failure } from "../bindings";
import { FailureText } from "../FailureText";

type Props = { failure: Failure; onRetry: () => void; onDismiss: () => void };

export function OpenFailure({ failure, onRetry, onDismiss }: Props) {
  const { t } = useTranslation();
  const note = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => void note.current!.scrollIntoView({ block: "nearest" }), []);
  return (
    <Card ref={note} className="open-failure">
      <FailureText failure={failure} />
      <div className="actions">
        <Button isSmall onClick={onRetry}>
          {t("actions.tryAgain")}
        </Button>
        <Button isSmall onClick={onDismiss}>
          {t("actions.close")}
        </Button>
      </div>
    </Card>
  );
}
