/*
 * Most selectors here are from DuckDuckGo's Autoconsent 19.6.0, under the Mozilla Public License 2.0:
 * https://mozilla.org/MPL/2.0/. Its source code is at
 * https://www.npmjs.com/package/@duckduckgo/autoconsent/v/19.6.0.
 */

/** Banners that the library handles in code, or not at all. */
const rule = (name, banner, button, more) => {
  const [host, inside] = Array.isArray(button) ? button : [undefined, button];
  const places = host ? [[host, inside]] : [[inside]];
  return { name, url: "", main: true, frame: false, buttons: places, banners: [[banner]], ...more };
};

const sourcepoint = "^https?://[^/]+/(us_pm/)?index\\.html\\?(.*&)?(message_id|requestUUID|consentUUID)=";

export const moreRules = [
  rule(
    "onetrust",
    "#onetrust-banner-sdk",
    "#onetrust-reject-all-handler, .js-reject-cookies, #onetrust-banner-sdk .onetrust-close-btn-handler",
  ),
  rule("sourcepoint", "#notice, .message-container", '[class*="sp_choice_type_"], [data-choice]', {
    url: sourcepoint,
    main: false,
    frame: true,
  }),
  rule(
    "cookiebot",
    "#CybotCookiebotDialog",
    "#CybotCookiebotDialogBodyButtonDecline, #CybotCookiebotDialogBodyLevelButtonLevelOptinDeclineAll",
  ),
  rule("klaro", ".klaro .cookie-notice, .klaro .cookie-modal", ".klaro .cn-decline"),
  rule("trustarc", "#truste-consent-track, #trustarc-banner-overlay", "#truste-consent-required"),
  rule("evidon", "#_evidon_banner, #_evidon-banner", "#_evidon-decline-button, #_evidon-barrier-declinebutton"),
  rule("uniconsent", ".unic", ".unic .unic-reject-all-button"),
  rule("uniconsent in a shadow root", ".unic", ["#uniccmp", ".unic .unic-reject-all-button"]),
  rule("tiktok", ".tiktok-cookie-banner", ["tiktok-cookie-banner", ".button-wrapper button"]),
  rule("admiral", "div[class*=CardHeader], div[class*=Card__]", "div[class*=Card] button"),
  rule("consentmanager", "#cmpbox", "#cmpbox .cmpboxbtnno"),
  rule("usercentrics", "[data-testid=uc-container]", ["#usercentrics-root", "[data-testid=uc-deny-all-button]"]),
  rule("usercentrics 3", "#uc-main-dialog", ["#usercentrics-cmp-ui", "[data-action-type=deny]"]),
  rule("osano", ".osano-cm-dialog", ".osano-cm-denyAll, .osano-cm-deny"),
  rule("fides", "#fides-banner", "#fides-banner .fides-reject-all-button"),
  rule("microsoft", "#wcpConsentBannerCtrl", "#wcpConsentBannerCtrl button"),
  rule("tealium", "#__tealiumGDPRecModal", "#__tealiumGDPRecModal #rejectAll"),
  rule("notion", "#consentManagerMainDialog", ["#transcend-consent-manager", "#consentManagerMainDialog button"], {
    url: "^https://www\\.notion\\.(com|so)/",
  }),
  rule("ikea", "#consent-banner", ["ikea-cookie-consent", "#consent-banner-close"], {
    url: "^https://www\\.ikea\\.com/",
  }),
];
