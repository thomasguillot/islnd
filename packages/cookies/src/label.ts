import { classifyButtonTextRegex } from "autoconsent/heuristic-classify";
import { BUTTON_NEVER_MATCH_PATTERNS } from "autoconsent/heuristic-patterns";

const paysOrIsLong = BUTTON_NEVER_MATCH_PATTERNS as RegExp[];
/** The library counts "Save my choices" as accepting. Rules only press that after unticking everything. */
const saves =
  /\b(sav|confirm|select|choice|preference|setting|submit)|speicher|auswahl|ausgewählt|einstellung|bestätig|opslaan|selectie|keuze|voorkeur|bevestig|enregistr|sélection|choix|confirmer|guardar|selecci|preferenc|salva|selezion|scelte|conferma|zapisz|wybran|potwierdź|spara|gem |lagre|tallenna|сохран|выбор/i;

/** What a button says, by the first of these texts that is known: that it rejects, leads there, or doesn't. */
export function say(texts: string[]): "rejects" | "leads" | "accepts" | "unknown" {
  for (const text of texts) {
    if (paysOrIsLong.some((pattern) => pattern.test(text.toLowerCase()))) return "accepts";
    const kind = classifyButtonTextRegex(text);
    if (kind === "reject") return "rejects";
    if (kind === "settings" || saves.test(text)) return "leads";
    if (kind !== "other") return "accepts";
  }
  return "unknown";
}
