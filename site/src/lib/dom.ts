export function setText(element: { textContent: string | null }, text: string): void {
  if (element.textContent !== text) element.textContent = text;
}
