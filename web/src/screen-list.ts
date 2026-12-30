// The screens as plain data. The browser checks read this list too, and they cannot load a
// component, because a component brings its styles with it.
import type { TextName } from "./language";

// An `area` is in the navigation, in this order. An `open` one needs no account: at every other
// address, whoever is not signed in sees the sign-in screen.
export const screenList = [
  { path: "/", title: "today.title", area: true },
  { path: "/calendar", title: "calendar.title", area: true },
  { path: "/history", title: "history.title", area: true },
  { path: "/chores", title: "chores.title", area: true },
  { path: "/household", title: "household.title", area: true },
  { path: "/about", title: "about.title", open: true },
  { path: "/server-knows", title: "serverKnows.title", open: true },
] as const satisfies readonly { path: string; title: TextName; area?: true; open?: true }[];
