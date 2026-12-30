export { topics, type Question, type Topic } from "./topics";

export type Part = { text: string; isName: boolean };

/** Splits an answer at its asterisks, which stand around the name of a button, switch or menu item. */
export const partsOf = (answer: string): Part[] =>
  answer
    .split("*")
    .map((text, at) => ({ text, isName: at % 2 === 1 }))
    .filter(({ text }) => text !== "");
