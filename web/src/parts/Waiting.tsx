import { useEffect, useState } from "react";
import type { Text } from "../language";

/** After this, in milliseconds, people wonder whether anything happens. */
const moment = 800;

/** Says what is awaited, but only once it takes a moment: most answers come before. */
export function Waiting({ children }: { children: Text }) {
  const [long, setLong] = useState(false);
  useEffect(() => {
    const timer = window.setTimeout(() => setLong(true), moment);
    return () => window.clearTimeout(timer);
  }, []);
  return <p role="status">{long && children}</p>;
}
