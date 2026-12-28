// Every screen of the app. To add one, name it in `screen-list.ts`, then give it its component here.
import type { ReactNode } from "react";
import type { TextName } from "./language";
import { screenList } from "./screen-list";
import { Calendar } from "./screens/Calendar";
import { Chores } from "./screens/Chores";
import { History } from "./screens/History";
import { Household } from "./screens/Household";
import { Today } from "./screens/Today";

const components: Record<(typeof screenList)[number]["path"], () => ReactNode> = {
  "/": Today,
  "/calendar": Calendar,
  "/history": History,
  "/chores": Chores,
  "/household": Household,
};

export const screens: readonly {
  path: string;
  title: TextName;
  area?: boolean;
  Screen: () => ReactNode;
}[] = screenList.map((screen) => ({ ...screen, Screen: components[screen.path] }));
