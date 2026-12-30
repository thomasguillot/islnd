import { Button, Pane } from "@islnd/glass";
import { partsOf, topics } from "@islnd/help";
import { CaretRight } from "@phosphor-icons/react/dist/csr/CaretRight";
import { Fragment, useId } from "react";
import { useTranslation } from "react-i18next";
import { Scroller } from "./Scroller";

const first = topics[0]!.questions[0]!;

export function HelpSheet({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const titleId = useId();
  return (
    <Pane className="sheet is-help" aria-labelledby={titleId} onClose={onClose}>
      <h2 id={titleId}>{t("help.title")}</h2>
      <Scroller className="sheet-all">
        {topics.map(({ title, questions }) => (
          <Fragment key={title}>
            <h3>{title}</h3>
            {questions.map((entry) => (
              <details key={entry.id}>
                <summary tabIndex={0} data-autofocus={entry === first || undefined}>
                  {entry.question}
                  <CaretRight aria-hidden />
                </summary>
                <p className="is-selectable">
                  {partsOf(entry.answer).map(({ text, isName }) => (isName ? <b key={text}>{text}</b> : text))}
                </p>
              </details>
            ))}
          </Fragment>
        ))}
      </Scroller>
      <div className="actions">
        <Button onClick={onClose}>{t("actions.close")}</Button>
      </div>
    </Pane>
  );
}
