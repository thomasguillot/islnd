import { createElement, type ComponentType } from "react";
import { renderToString } from "react-dom/server";

const styles = / style="([^"]*)"/g;
const render = (component: ComponentType) => renderToString(createElement(component));

/** The page's policy refuses style attributes. What the kit puts in them before it runs is in the stylesheets. */
export const htmlOf = (component: ComponentType) => render(component).replace(styles, "");

export const stylesOf = (component: ComponentType) => [...render(component).matchAll(styles)].map(([, style]) => style!);
