import { useEffect, useState } from "react";
import { type Text, useText } from "../language";

/** After this, in milliseconds, people wonder whether anything happens. */
export const moment = 800;
/** After this it is no slow phone any more. The keeper may wait for another tab, for two minutes. */
const long = 10_000;

/** Whether something goes on for longer than this many milliseconds. */
export function useLasts(going: boolean, milliseconds: number): boolean {
  const [lasts, setLasts] = useState(false);
  useEffect(() => {
    if (!going) {
      return;
    }
    const timer = window.setTimeout(() => setLasts(true), milliseconds);
    return () => {
      window.clearTimeout(timer);
      setLasts(false);
    };
  }, [going, milliseconds]);
  return lasts;
}

/** What to say while something goes on: `what`, and after a while what may be in the way. */
export function useDoing(what: Text | null): Text | null {
  const text = useText();
  const lasts = useLasts(what !== null, long);
  return lasts ? text("server.long") : what;
}

/** Says what is awaited, but only once it takes a moment: most answers come before. */
export function Waiting({ children }: { children: Text }) {
  const lasts = useLasts(true, moment);
  const said = useDoing(children);
  return <p role="status">{lasts && said}</p>;
}
