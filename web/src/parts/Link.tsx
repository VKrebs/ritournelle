import type { MouseEvent } from "react";
import { goTo } from "../address";
import type { Text } from "../language";
import type { productName } from "../product";

type Props = {
  to: string;
  className?: string | undefined;
  /** Whether it leads to where one is. */
  current?: boolean;
  children: Text | typeof productName;
};

/** A link to an address of the app. It is a real link, so the browser can do the rest with it. */
export function Link({ to, className, current, children }: Props) {
  function follow(event: MouseEvent<HTMLAnchorElement>) {
    const { target } = event.currentTarget;
    // A new tab or window, or a download, is the browser's to open.
    const elsewhere =
      event.button !== 0 ||
      event.ctrlKey ||
      event.metaKey ||
      event.shiftKey ||
      event.altKey ||
      (target !== "" && target !== "_self");
    if (!elsewhere) {
      event.preventDefault();
      goTo(to);
    }
  }

  return (
    <a href={to} className={className} aria-current={current ? "page" : undefined} onClick={follow}>
      {children}
    </a>
  );
}
