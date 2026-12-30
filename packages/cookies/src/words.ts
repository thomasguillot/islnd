/** Without accents, marks and capitals, so that one spelling stands for all. Money signs stay. */
export function plain(text: string): string {
  return text
    .normalize("NFKD")
    .replace(/\p{M}+|['’‘`´]/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\p{Sc}]+/gu, " ")
    .trim();
}

/**
 * Everything a button may say to count as rejecting, as patterns for the whole text. What names
 * accepting, saving, paying or signing in is not in here, not even "Accept only necessary cookies".
 */
const REJECTS: Record<string, string[]> = {
  en: [
    "(no )?(i )?(reject|refuse|decline|deny)( all)?( (cookies|trackers))?( and close)?",
    "(reject|refuse|decline|deny)( all)? (optional|additional|non essential|nonessential|non necessary|unnecessary|analytics|marketing|advertising|tracking|third party) cookies",
    "(reject|refuse|decline|deny)( all)? (optional|non essential|nonessential|non necessary|unnecessary)",
    "(i )?disagree( and close)?",
    "(i )?(do not|dont) (accept|allow|agree)( to)?( (all|any|optional))?( cookies)?",
    "(continue|proceed) without (accepting|agreeing|consent|consenting|cookies)( cookies)?",
    "(strictly )?(necessary|essential|required) (cookies )?only",
    "(necessary|essential|required) only cookies",
    "(use |keep )?only (strictly )?(necessary|essential|required)( cookies)?",
    "use (strictly )?(necessary|essential|required) cookies only",
    "disagree to our data processing and close",
  ],
  fr: [
    "(non )?(je )?(refuse|refuser|rejeter|rejette|decliner|decline)( tout| tous)?( et (fermer|continuer))?",
    "tout (refuser|rejeter|decliner)( et (fermer|continuer))?",
    "(je )?(refuse|refuser|rejeter|rejette)( tous)?( les)? (cookies|traceurs)( (optionnels|facultatifs|non essentiels|non necessaires|additionnels|supplementaires))?",
    "(continuer|poursuivre|naviguer|fermer)( (ma|la|votre) (navigation|visite|lecture))? sans (accepter|consentir)( les cookies)?",
    "(uniquement|seulement) (les |des )?(cookies )?(strictement )?(essentiels|necessaires|obligatoires|indispensables)",
    "(les )?(cookies )?(strictement )?(essentiels|necessaires|obligatoires|indispensables) (uniquement|seulement)",
    "(je )?(naccepte pas|ne pas accepter)( les cookies)?",
    "refuser notre traitement des donnees et fermer",
    "refuser lutilisation de cookies et dautres donnees aux fins decrites",
  ],
  de: [
    "((alle|alles) )?((optionalen?|nicht notwendigen?|nicht erforderlichen?|nicht essenziellen?) )?(cookies )?(ablehnen|verweigern)( und schließen)?",
    "(ich )?lehne( (alle|alles))?( cookies)? ab",
    "(ich )?(stimme )?nicht (zu|zustimmen|einverstanden|akzeptieren)",
    "ohne (einwilligung|zustimmung|akzeptieren) (weiter|fortfahren|weitersurfen)",
    "(weiter|fortfahren) ohne (einwilligung|zustimmung|zustimmen|(zu )?akzeptieren|cookies)",
    "nur (technisch |unbedingt )?(notwendige|erforderliche|essenzielle|essentielle)( cookies)?( (verwenden|nutzen|setzen))?",
  ],
  es: [
    "(rechazar|rechazo|rechazarlas|denegar|declinar)( (todo|todas|todos))?( y (cerrar|continuar))?",
    "(rechazar|rechazo|denegar)( todas)?( las)? cookies( (opcionales|adicionales|no esenciales|no necesarias))?",
    "(continuar|seguir|navegar) sin (aceptar|consentir)( (las )?cookies)?",
    "(usar |utilizar )?(solo|solamente|unicamente) (las )?(cookies )?(estrictamente )?(necesarias|esenciales|imprescindibles)",
    "(cookies )?(necesarias|esenciales) (solo|solamente|unicamente)",
    "no (acepto|aceptar|permitir)( (las )?cookies)?",
  ],
  it: [
    "(rifiuta|rifiutare|rifiuto|nega)( (tutto|tutti))?( e (chiudi|continua|prosegui))?",
    "(rifiuta|rifiutare|rifiuto)( tutti)?( i)? cookies?( (opzionali|non necessari|non essenziali|non tecnici))?",
    "(continua|continuare|prosegui|proseguire|naviga) senza (accettare|consenso)( i cookies?)?",
    "(usa )?(solo|soltanto) (i )?(cookies? )?(strettamente )?(necessari|essenziali|tecnici)",
    "non (accetto|accettare)( i cookies?)?",
  ],
  nl: [
    "(alles |alle |alle cookies |cookies |optionele cookies |niet noodzakelijke cookies )?(weigeren|afwijzen)( en (sluiten|doorgaan))?",
    "(ik )?weiger( (alles|alle|cookies|alle cookies|optionele cookies))?",
    "wijs (alles|alle|cookies|alle cookies|optionele cookies) af",
    "(doorgaan|ga door|ga verder|verder|verdergaan) zonder (te )?(accepteren|toestemming|akkoord|cookies)",
    "(alleen|enkel) (de )?(strikt )?(noodzakelijke?|essentiele|vereiste)( cookies)?( gebruiken)?",
    "niet (accepteren|akkoord|toestaan)",
  ],
  pt: [
    "(rejeitar|rejeito|recusar|recuso|negar)( (tudo|todos|todas))?( e (fechar|continuar))?",
    "(rejeitar|rejeito|recusar|recuso)( todos)?( os)? cookies( (opcionais|adicionais|nao essenciais|nao necessarios))?",
    "(continuar|prosseguir|navegar) sem (aceitar|consentir)( (os )?cookies)?",
    "(usar )?(apenas|somente|so) (os )?(cookies )?(estritamente )?(necessarios|essenciais|obrigatorios)",
    "nao (aceito|aceitar|permitir)( (os )?cookies)?",
  ],
  pl: [
    "(odrzuć|odrzucam|odrzucić|odmów|odmawiam)( (wszystko|wszystkie|opcjonalne|wszystkie opcjonalne))?( ((pliki )?cookies?|ciasteczka))?",
    "nie (zgadzam się|akceptuję|akceptuj|wyrażam zgody)( na (wszystkie )?(pliki )?cookies?)?",
    "(kontynuuj|przejdź dalej|kontynuuj przeglądanie) bez (akceptacji|akceptowania|zgody|wyrażania zgody)",
    "(tylko|wyłącznie) (ściśle )?(niezbędne|konieczne|wymagane)( ((pliki )?cookies?|ciasteczka))?",
  ],
  sv: [
    "(nej )?(avvisa|neka|avböj)( (alla|allt))?( (valfria|icke nödvändiga|onödiga))?( (cookies|kakor))?",
    "fortsätt utan att (acceptera|godkänna|samtycka)",
    "(använd )?(bara|endast|enbart) (strikt |absolut )?nödvändiga( (cookies|kakor))?",
    "(tillåt|acceptera|godkänn) inte( (cookies|kakor))?",
  ],
  da: [
    "(nej )?afvis( (alle|alt))?( (valgfrie|ikke nødvendige|unødvendige))?( cookies)?",
    "fortsæt uden (at (acceptere|samtykke)|accept|samtykke)",
    "(brug )?kun (strengt )?nødvendige( cookies)?",
    "accepter ikke( cookies)?",
  ],
  no: [
    "(nei )?(avvis|avslå)( (alle|alt))?( (valgfrie|ikke nødvendige|unødvendige))?( (cookies|informasjonskapsler))?",
    "fortsett uten (å (godta|akseptere|samtykke)|samtykke)",
    "(bruk )?(kun|bare) (strengt )?nødvendige( (cookies|informasjonskapsler))?",
    "ikke (godta|tillat)( (cookies|informasjonskapsler))?",
  ],
  fi: [
    "(hylkää|hylkään|kiellä|estä)( kaikki)?( (valinnaiset|muut kuin välttämättömät|ei välttämättömät))?( evästeet)?",
    "jatka hyväksymättä( evästeitä)?",
    "(käytä )?vain (välttämättömät|välttämättömiä|pakolliset|tarpeelliset)( (evästeet|evästeitä))?",
    "en hyväksy( evästeitä)?",
  ],
  cs: [
    "(odmítnout|odmítám|zamítnout|zakázat)( (vše|všechny|volitelné|nepovinné|všechny volitelné))?( (soubory )?cookies?)?",
    "pokračovat bez (souhlasu|přijetí|udělení souhlasu)",
    "(použít )?(pouze|jen|jenom) (nezbytně )?(nezbytné|nutné)( (soubory )?cookies?)?",
    "(nesouhlasím|nepřijímám|nepřijmout)( (soubory )?cookies?)?",
  ],
};

const written = (pattern: string) => pattern.normalize("NFKD").replace(/\p{M}+/gu, "");
const rejects = new RegExp(`^(?:${Object.values(REJECTS).flat().map(written).join("|")})$`);

/** Letters nobody sees, some of which turn the ones around them. */
const HIDDEN = /[\u061c\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/;

export const isRejection = (text: string) => !HIDDEN.test(text) && rejects.test(plain(text));

const COOKIES =
  /cookie|kakor|informasjonskapsl|evaste|ciasteczk|\btraceurs?\b|\brastreadores\b/;
/** Also means other things, as an issue tracker does. */
const PRIVACY =
  /\btrackers?\b|\bconsent|einwilligung|zustimmung|consentimi?ento|consenso|toestemming|\bzgod[aeyn]|samtyck|samtykke|suostumu|souhlas|privacy|vie privee|datenschutz|privacidade?\b|riservatezza|integritet|personvern|privatliv|yksityisyy|tietosuoj|soukromi|prywatnosc|donnees personnelles/;

/** Whether a text is about cookies. Privacy alone is only enough if not `isStrict`. */
export function isAboutCookies(text: string, isStrict: boolean): boolean {
  const words = plain(text);
  return COOKIES.test(words) || (!isStrict && PRIVACY.test(words));
}

const PAYS =
  /\bsubscri|\bsuscri|abonn|\babo\b|abbona|sottoscri|\bassin(ar|e|atura|ante)|\bsubskry|\bprenumer|\bpredplat|\btilaa|\bpay(ing)?\b|\bpaid\b|\bpayer\b|\bpayant|\bbezahl|\bpagar\b|\bpagamento\b|\bbetaal|\bbetal|\bplatit\b|\bzaplac|\bmaksa|\bad free\b|\bsans pub|\bwerbefrei|\p{Sc} ?\d|\d ?(\p{Sc}|eur\b|euros?\b|kr\b|zl\b|kc\b)/u;

/** Whether a banner offers paying or a subscription, which rejecting would then stand for. */
export const asksForMoney = (text: string) => PAYS.test(plain(text));
