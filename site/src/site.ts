const repository = "https://github.com/thomasguillot/islnd";

export const site = {
  url: "https://islnd.space.fast/",
  title: "islnd",
  description:
    "islnd is a free Mac app that turns any website into its own app, with its own icon, window, and login.",
  indexable: false,
};

export const needs = { chip: "Apple silicon", system: "macOS 13 or later" };

export const links = {
  repository,
  license: `${repository}/blob/main/LICENSE`,
  build: `${repository}#build`,
  download: `${repository}/releases/latest`,
  releases: `${repository}/releases`,
  newIssue: `${repository}/issues/new`,
};
