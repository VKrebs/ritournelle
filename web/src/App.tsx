import { useEffect, useState } from "react";
import { loadCore } from "./core";
import { useText } from "./language";
import { productName } from "./product";

export function App() {
  const text = useText();
  // Not there while loading, and `null` if it cannot be had. The words are chosen when drawing.
  const [version, setVersion] = useState<string | null>();

  useEffect(() => {
    loadCore()
      .then((core) => setVersion(core.version()))
      .catch((error: unknown) => {
        console.error(error);
        setVersion(null);
      });
  }, []);

  return (
    <main>
      <h1>{productName}</h1>
      <p role="status" data-testid="core-version">
        {version === undefined ? text("version.loading") : (version ?? text("version.unavailable"))}
      </p>
    </main>
  );
}
