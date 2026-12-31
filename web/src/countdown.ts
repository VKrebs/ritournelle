// Counts seconds down on the screen.
import { useEffect, useState } from "react";

/** The seconds that are left, and how to begin. A device that slept meanwhile counts that too. */
export function useCountdown(): [left: number, begin: (seconds: number) => void] {
  const [end, setEnd] = useState(0);
  const [left, setLeft] = useState(0);

  useEffect(() => {
    if (end === 0) {
      return;
    }
    const timer = window.setInterval(() => {
      const next = Math.max(0, Math.ceil((end - Date.now()) / 1000));
      // Never more than before, if the clock is set back meanwhile.
      setLeft((before) => Math.min(before, next));
      if (next === 0) {
        setEnd(0);
      }
    }, 250);
    return () => window.clearInterval(timer);
  }, [end]);

  function begin(seconds: number) {
    setLeft(seconds);
    setEnd(Date.now() + seconds * 1000);
  }

  return [left, begin];
}
