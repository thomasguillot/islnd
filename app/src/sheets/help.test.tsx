import { topics } from "@islnd/help";
import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { anApp } from "../test/apps";
import { helpWanted, renderPage, resetBackend } from "../test/page";

beforeEach(() => resetBackend(anApp("Gmail")));

const button = () => screen.findByRole("button", { name: "Help" });
const help = () => screen.queryByRole("dialog", { name: "Help" });
const choose = () => act(async () => helpWanted());

test("the button in the title bar opens every question, closed, and gets focus back", async () => {
  const { user } = renderPage();
  await user.click(await button());
  const questions = [...help()!.querySelectorAll("summary")];
  expect(questions.map((question) => question.textContent)).toEqual(
    topics.flatMap((topic) => topic.questions.map(({ question }) => question)),
  );
  expect(help()!.querySelector("details[open]")).toBeNull();
  await waitFor(() => expect(document.activeElement).toBe(questions[0]));
  await user.click(within(help()!).getByRole("button", { name: "Close" }));
  expect(help()).toBeNull();
  expect(document.activeElement).toBe(await button());
});

test("an answer sets the names of controls apart and shows no asterisks", async () => {
  const { user } = renderPage();
  await user.click(await button());
  expect(within(help()!).getByText("New app", { selector: "b" })).toBeTruthy();
  expect(help()!.textContent).not.toContain("*");
});

test("the menu bar opens it on top of a sheet, which keeps what was typed", async () => {
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "Options for Gmail" }));
  await user.click(screen.getByRole("menuitem", { name: "Settings…" }));
  const name = screen.getByRole("textbox", { name: "Name" });
  await user.clear(name);
  await user.type(name, "Work Mail");
  await choose();
  expect(help()).toBeTruthy();
  await user.keyboard("{Escape}");
  expect(help()).toBeNull();
  expect(screen.queryByRole("dialog", { name: "Discard your changes?" })).toBeNull();
  expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Name" }).value).toBe("Work Mail");
  expect(document.activeElement).toBe(name);
});

test("the menu bar takes the place of an app's menu", async () => {
  const { user } = renderPage();
  await user.click(await screen.findByRole("button", { name: "Options for Gmail" }));
  await choose();
  expect(screen.queryByRole("menu")).toBeNull();
  await choose();
  expect(screen.getAllByRole("dialog")).toHaveLength(1);
});
