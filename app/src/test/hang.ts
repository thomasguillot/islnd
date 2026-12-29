const hanging = new Set<() => void>();

/** A command that doesn't answer for as long as the test runs. */
export const hang = <Result>() =>
  new Promise<Result>((_, reject) => hanging.add(() => reject({ code: "unexpected", detail: null })));

export async function letGo() {
  for (const end of hanging) end();
  hanging.clear();
  await new Promise((resolve) => setTimeout(resolve));
}
