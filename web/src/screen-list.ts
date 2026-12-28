// The screens as plain data. The browser checks read this list too, and they cannot load a
// component, because a component brings its styles with it.
import type { TextName } from "./language";

export const screenList = [{ path: "/", title: "today.title" }] as const satisfies readonly {
  path: string;
  title: TextName;
}[];
