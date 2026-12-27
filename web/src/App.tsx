import { useEffect, useState } from "react";
import { loadCore } from "./core";

export function App() {
  const [version, setVersion] = useState("…");

  useEffect(() => {
    loadCore()
      .then((core) => setVersion(core.version()))
      .catch((error: unknown) => {
        console.error(error);
        setVersion("unavailable");
      });
  }, []);

  return (
    <main>
      <h1>Ritournelle</h1>
      <p role="status" data-testid="core-version">
        {version}
      </p>
    </main>
  );
}
