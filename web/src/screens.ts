// Every screen of the app. To add one, name it in `screen-list.ts`, then give it its component here.
import type { ReactNode } from "react";
import type { TextName } from "./language";
import { screenList } from "./screen-list";
import { Today } from "./screens/Today";

const components: Record<(typeof screenList)[number]["path"], () => ReactNode> = {
  "/": Today,
};

export const screens: readonly { path: string; title: TextName; Screen: () => ReactNode }[] =
  screenList.map((screen) => ({ ...screen, Screen: components[screen.path] }));
