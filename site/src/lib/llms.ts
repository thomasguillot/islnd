import { partsOf, topics, type Question } from "@islnd/help";
import { links, needs, site } from "../site";

const page = (path: string) => new URL(path, site.url).href;

const plain = (text: string) =>
  partsOf(text)
    .map(({ text, isName }) => (isName ? `**${text}**` : text))
    .join("")
    .replaceAll("\u00a0", " ");

const questions = topics.flatMap((topic) => topic.questions);

function answerTo(id: string) {
  const found = questions.find((question) => question.id === id);
  if (!found) throw new Error(`The help has no question "${id}"`);
  return `**${plain(found.question)}** ${plain(found.answer)}`;
}

const start = [
  `# ${site.title}`,
  `> ${site.description}`,
  `${site.title} is free and MIT-licensed. It needs a Mac with ${needs.chip} and ${needs.system}.`,
];

const facts = [
  `An app made with ${site.title} is a program of its own in your Applications folder, not a shortcut that opens a page in your browser.`,
  ...["own-login", "where-logins-are", "what-islnd-sees", "passkeys", "extensions"].map(answerTo),
];

const link = (name: string, url: string, note: string) => `- [${name}](${url}): ${note}`;

const section = (title: string, lines: string[]) => [`## ${title}`, lines.join("\n")];

const file = (blocks: string[]) => `${blocks.join("\n\n")}\n`;

export const llms = () =>
  file([
    ...start,
    facts.map((fact) => `- ${fact}`).join("\n"),
    ...section("Help", [
      link("Help", page("help/"), "questions and answers about using islnd"),
      link("All the help answers", page("llms-full.txt"), "the same answers as one text file"),
    ]),
    ...section("Source code", [
      link("GitHub repository", links.repository, "the code of the app and of this website"),
      link("Build instructions", links.build, "how to build islnd from the source"),
    ]),
    ...section("Download", [
      link("Releases", links.releases, "published versions of islnd; if none is listed, build it from the source"),
    ]),
    ...section("License", [link("MIT License", links.license, "the terms for the source code")]),
  ]);

const asked = ({ id, question, answer }: Question) => [`### [${plain(question)}](${page(`help/#${id}`)})`, plain(answer)];

export const llmsFull = () =>
  file([...start, ...topics.flatMap(({ title, questions }) => [`## ${title}`, ...questions.flatMap(asked)])]);
