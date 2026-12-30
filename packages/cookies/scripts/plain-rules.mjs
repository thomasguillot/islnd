/**
 * Banners that the library handles with code of its own, some of it in the page's world. These only
 * press the reject button, when there is one on screen, with the library's own selectors.
 */
const plain = (name, detect, button) => ({
  name,
  detectCmp: [{ exists: detect }],
  detectPopup: [{ visible: button, check: "any" }],
  optOut: [{ wait: 500 }, { waitForThenClick: button }],
  optIn: [],
});

const rejectAll =
  "Afvis alle|Reject all|Odbaci sve|Rechazar todo|Atmesti visus|Odmítnout vše|Απόρριψη όλων|Rejeitar tudo|Tümünü reddet|Отклонить все|Noraidīt visu|Avvisa alla|Odrzuć wszystkie|Alles afwijzen|Отхвърляне на всички|Rifiuta tutto|Zavrni vse|Az összes elutasítása|Respingeți tot|Alles ablehnen|Tout rejeter|Odmietnuť všetko|Lükka kõik tagasi|Hylkää kaikki";
const says = (texts) => texts.split("|").map((text) => `contains(., '${text}')`).join(" or ");

export const plainRules = [
  plain(
    "Cybotcookiebot",
    "#CybotCookiebotDialog",
    "#CybotCookiebotDialogBodyButtonDecline, #CybotCookiebotDialogBodyLevelButtonLevelOptinDeclineAll",
  ),
  plain("Klaro", ".klaro .cn-decline", ".klaro .cn-decline"),
  plain("TrustArc-top", "#truste-consent-required", "#truste-consent-required"),
  plain(
    "Evidon",
    "#_evidon_banner, #_evidon-barrier-wrapper",
    "#_evidon-decline-button, #_evidon-barrier-declinebutton",
  ),
  plain("Uniconsent", ".unic .unic-reject-all-button", ".unic .unic-reject-all-button"),
  plain("Uniconsent-shadow", "#uniccmp", ["#uniccmp", ".unic .unic-reject-all-button"]),
  plain("tiktok.com", "tiktok-cookie-banner", ["tiktok-cookie-banner", ".button-wrapper button:first-child"]),
  plain(
    "Admiral",
    "div > div[class*=Card] > div[class*=Frame] > div[class*=Pills] > button[class*=Pills__StyledPill]",
    `xpath///button[${says(rejectAll)}]`,
  ),
  plain("consentmanager.net", "#cmpbox", "#cmpbox .cmpboxbtnno"),
  plain("usercentrics-api", "#usercentrics-root", ["#usercentrics-root", "[data-testid=uc-deny-all-button]"]),
  plain("usercentrics-cmp-ui", "#usercentrics-cmp-ui", ["#usercentrics-cmp-ui", "[data-action-type=deny]"]),
  plain("osano", ".osano-cm-window", ".osano-cm-denyAll, .osano-cm-deny"),
  plain(
    "fides",
    "#fides-overlay-wrapper #fides-banner",
    "#fides-banner.fides-banner:not(.fides-banner-hidden) .fides-reject-all-button",
  ),
  plain("microsoft.com", "#wcpConsentBannerCtrl", `xpath///*[@id='wcpConsentBannerCtrl']//button[${says("Reject|Ablehnen")}]`),
  plain(
    "Tealium",
    "#__tealiumGDPRecModal, #__tealiumGDPRcpPrefs",
    "#__tealiumGDPRecModal #rejectAll, #__tealiumGDPRcpPrefs #preferences_prompt_reject_all_submit",
  ),
];
