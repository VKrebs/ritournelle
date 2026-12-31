import type { Text } from "../language";
import { useHousehold } from "../session";

/** Says that an area is empty, which nobody can know before the household is open. */
export function NothingYet({ children }: { children: Text }) {
  return useHousehold() && <p>{children}</p>;
}
