import { expect, test } from "vitest";
import { asksForMoney, isAboutCookies, isRejection } from "./words";

test.each([
  "Reject all", "REJECT ALL COOKIES", "Reject", "Reject additional cookies", "Reject Optional Cookies", "Reject all non-essential cookies",
  "Decline", "Necessary cookies only", "Essential only cookies", "Do not allow cookies", "Don’t accept", "Disagree and close",
  "Refuse non-essential cookies", "Continue without accepting", "Use necessary cookies only",
  "Tout refuser", "TOUT REFUSER", "Refuser", "non, je refuse", "Continuer sans accepter →", "Cookies essentiels uniquement",
  "Uniquement les cookies nécessaires", "Refuser tous les cookies",
  "Refuser l'utilisation de cookies et d'autres données aux fins décrites",
  "Alle ablehnen", "Ablehnen", "Alle Cookies ablehnen", "Optionale Cookies ablehnen", "Nur notwendige Cookies", "Weiter ohne Einwilligung",
  "Rechazar todo", "Rechazar todas las cookies", "Solo cookies necesarias", "Continuar sin aceptar",
  "Rifiuta tutto", "Rifiuta", "Solo cookie necessari", "Continua senza accettare",
  "Alles weigeren", "Weigeren", "Alleen noodzakelijke cookies", "Doorgaan zonder accepteren",
  "Rejeitar tudo", "Recusar todos os cookies", "Apenas cookies necessários", "Continuar sem aceitar",
  "Odrzuć wszystkie", "Odrzuć", "Tylko niezbędne", "Kontynuuj bez akceptacji",
  "Avvisa alla", "Neka", "Endast nödvändiga kakor", "Fortsätt utan att acceptera",
  "Afvis alle", "Kun nødvendige", "Fortsæt uden at acceptere",
  "Avvis alle", "Avslå", "Bare nødvendige informasjonskapsler",
  "Hylkää kaikki", "Vain välttämättömät evästeet", "Jatka hyväksymättä",
  "Odmítnout vše", "Odmítnout", "Pouze nezbytné", "Pokračovat bez souhlasu",
])("%s rejects", (text) => {
  expect(isRejection(text)).toBe(true);
});

test.each([
  "", "×", "OK", "Close", "No", "Accept all", "Accept selected", "Accept all and save", "Save", "Save and exit", "Confirm my choices", "Settings",
  "Reject all changes", "Reject changes", "Reject invitation", "Reject request", "Decline invitation", "Reject 3", "Reject offer",
  "Refuse and subscribe", "Reject all and subscribe", "Reject and pay", "Reject all for €3", "Reject, accept", "Reject all or accept all",
  "Accept only necessary cookies", "Nur notwendige Cookies akzeptieren",
  "Déjà abonné ? Connectez-vous", "Refuser et s'abonner", "S’abonner et refuser les cookies", "Refuser et payer", "SUBSCRIBE AND DECLINE",
  "Rifiuta e abbonati", "Ablehnen und abonnieren", "Rechazar y pagar", "Odrzuć zaproszenie", "Refuser l'invitation", "Alle Änderungen ablehnen",
  "\u202eReject all", "Reject\u200b all", "Refuser\ufeff",
  "Delete account", "Sign out", "Publish", "Unreject", "Please reject all",
])("%s doesn't", (text) => {
  expect(isRejection(text)).toBe(false);
});

test("a banner is about cookies, trackers, consent or privacy", () => {
  for (const text of ["We use cookies", "Des traceurs", "Vår kakor", "Evästeet", "Pliki ciasteczka", "Vaše soukromí", "Ihre Einwilligung"]) {
    expect(isAboutCookies(text, false), text).toBe(true);
  }
  for (const text of ["12 changes", "Reject all", "A package track", "Anna wants to join", ""]) {
    expect(isAboutCookies(text, false), text).toBe(false);
  }
  expect(isAboutCookies("Privacy", true)).toBe(false);
  expect(isAboutCookies("Our cookies", true)).toBe(true);
  expect(isAboutCookies("Issue tracker", true)).toBe(false);
  expect(isAboutCookies("Our partners use trackers", false)).toBe(true);
});

test("a price or a subscription is noticed", () => {
  for (const text of ["Reject and subscribe", "2,99 € par mois", "for $3", "S'abonner", "Pay or accept", "Jetzt abonnieren", "Abo ab 3 Euro", "suscríbete"]) {
    expect(asksForMoney(text), text).toBe(true);
  }
  for (const text of ["We use cookies to display ads", "Our 133 partners", "about us", "expire after 180 days", "réseaux sociaux"]) {
    expect(asksForMoney(text), text).toBe(false);
  }
});
