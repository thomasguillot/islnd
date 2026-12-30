// @vitest-environment jsdom
import { beforeEach, expect, test } from "vitest";
import { mayPress } from "./press";

const here = "https://example.com/news?page=2#top";

function may(html: string, mustSay = false): boolean {
  document.body.innerHTML = html;
  const pressed = document.querySelector<HTMLElement>("[data-press]")!;
  for (const one of document.querySelectorAll<HTMLElement>("*")) {
    Object.defineProperty(one, "innerText", { value: one.textContent, configurable: true });
  }
  return mayPress(pressed, here, mustSay);
}

beforeEach(() => void (document.body.innerHTML = ""));

test("a button is pressed unless it says that it accepts", () => {
  expect(may("<button data-press>Reject all</button>")).toBe(true);
  expect(may("<button data-press></button>")).toBe(true);
  expect(may("<button><span data-press>Accept all</span></button>")).toBe(false);
  expect(may('<button data-press aria-label="Close">×</button>')).toBe(false);
  expect(may('<input type="submit" data-press value="Accept">')).toBe(false);
});

test("where the rule says nothing, the button has to", () => {
  expect(may("<button data-press>Reject all</button>", true)).toBe(true);
  expect(may("<button data-press>Weather</button>", true)).toBe(false);
  expect(may("<button data-press></button>", true)).toBe(false);
  expect(may('<label><input type="checkbox" data-press> Ads</label>', true)).toBe(false);
});

test("a switch can be turned off, whatever it is for", () => {
  expect(may('<input type="checkbox" data-press aria-label="Accept all">')).toBe(true);
  expect(may('<button role="switch" data-press>Allow ads</button>')).toBe(true);
});

test("a link is only pressed when it stays on the page", () => {
  for (const href of ["#", "#no", "javascript:void(0)", "/news?page=2#no"]) {
    expect(may(`<a data-press href="${href}">Reject</a>`), href).toBe(true);
  }
  for (const href of ["", "/", "/news?page=2", "https://example.org/#no", "mailto:a@example.com", "https://["]) {
    expect(may(`<a data-press href="${href}">Reject</a>`), href).toBe(false);
  }
  expect(may('<a href="/out"><b data-press>Reject</b></a>')).toBe(false);
  expect(may('<a data-press href="#" download>Reject</a>')).toBe(false);
  expect(may('<a data-press href="#" ping="https://example.org">Reject</a>')).toBe(false);
  expect(may("<a data-press>Reject</a>")).toBe(true);
});

test("a form is only sent to the same site, in the same window", () => {
  const form = (form: string, button = "") => `<form ${form}><button data-press ${button}>Reject</button></form>`;
  expect(may(form(""))).toBe(true);
  expect(may(form('action="/cookies" method="post"'))).toBe(true);
  expect(may(form('action="https://example.org/"'))).toBe(false);
  expect(may(form("", 'formaction="https://example.org/"'))).toBe(false);
  expect(may(form('target="_blank"'))).toBe(false);
  expect(may('<form id="f" action="https://example.org/"></form><button form="f" data-press>Reject</button>')).toBe(false);
});

test("a field can't stand in for what its form is asked", () => {
  const fields = '<input name="action"><input name="getAttribute"><input name="closest">';
  expect(may(`<form action="https://example.org/">${fields}<button data-press>Reject</button></form>`)).toBe(false);
});

test("a field for files is never pressed", () => {
  expect(may('<input type="FILE" data-press>')).toBe(false);
});
