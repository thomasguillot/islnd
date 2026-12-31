import { useTranslation } from "react-i18next";
import type { NewVersion, NoteBlock } from "../bindings";

const elements = { plain: "span", strong: "b", code: "code" } as const;

function Parts({ parts }: Pick<NoteBlock, "parts">) {
  return parts.map(({ text, look }, at) => {
    const Element = elements[look];
    return <Element key={at}>{text}</Element>;
  });
}

/** Bullets that follow each other make one list. */
function groupsOf(blocks: NoteBlock[]): NoteBlock[][] {
  const groups: NoteBlock[][] = [];
  for (const block of blocks) {
    const last = groups.at(-1);
    if (block.kind === "bullet" && last?.[0]!.kind === "bullet") last.push(block);
    else groups.push([block]);
  }
  return groups;
}

/** What GitHub says about each version, only ever as text. */
export function ReleaseNotes({ notes }: Pick<NewVersion, "notes">) {
  const { t } = useTranslation();
  if (notes.length === 0) return <p>{t("update.noNotes")}</p>;
  return notes.map(({ version, blocks }) => (
    <section key={version}>
      {notes.length > 1 && <h3>{t("update.version", { version })}</h3>}
      {groupsOf(blocks).map((group, at) => {
        const { kind, parts } = group[0]!;
        if (kind === "heading") return <h4 key={at}><Parts parts={parts} /></h4>;
        if (kind === "paragraph") return <p key={at}><Parts parts={parts} /></p>;
        return (
          <ul key={at} role="list">
            {group.map((bullet, index) => <li key={index}><Parts parts={bullet.parts} /></li>)}
          </ul>
        );
      })}
    </section>
  ));
}
