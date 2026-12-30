// Every screen of the app. To add one, name it in `screen-list.ts`, then give it its component here.
import type { ReactNode } from "react";
import type { TextName } from "./language";
import { screenList } from "./screen-list";
import { About } from "./screens/About";
import { Calendar } from "./screens/Calendar";
import { Chores } from "./screens/Chores";
import { History } from "./screens/History";
import { Household } from "./screens/Household";
import { ServerKnows } from "./screens/ServerKnows";
import { Today } from "./screens/Today";

const components: Record<(typeof screenList)[number]["path"], () => ReactNode> = {
  "/": Today,
  "/calendar": Calendar,
  "/history": History,
  "/chores": Chores,
  "/household": Household,
  "/about": About,
  "/server-knows": ServerKnows,
};

export const screens: readonly {
  path: string;
  title: TextName;
  area?: boolean;
  open?: boolean;
  Screen: () => ReactNode;
}[] = screenList.map((screen) => ({ ...screen, Screen: components[screen.path] }));
