import { useEffect, useState } from "react";
import { keep, kept } from "../device";
import { useText } from "../language";
import { Page } from "../parts/Page";
import { StandaloneLink } from "../parts/StandaloneLink";
import { productName, projectAddress } from "../product";

/** The version of this build. `vite.config.ts` puts it here, from `Cargo.toml`. */
declare const VERSION: string;

/** The name under which the address of the source is kept. */
const keptSource = "source";

/** Whether a link may lead there. Whatever the server or the device says, nothing else runs. */
function isWebAddress(value: unknown): value is string {
  return typeof value === "string" && /^https?:\/\//.test(value);
}

/** The address of the source: as the server last named it, or else the project's own. */
function useSource(): string {
  const [source, setSource] = useState(() => {
    const last = kept(keptSource);
    return isWebAddress(last) ? last : projectAddress;
  });

  useEffect(() => {
    fetch("/api/about")
      .then((answer) => answer.json())
      .then(({ source: named }: { source?: unknown }) => {
        if (isWebAddress(named)) {
          keep(keptSource, named);
          setSource(named);
        }
      })
      // The server cannot be reached, or something else answered. What is shown stays.
      .catch(() => {});
  }, []);

  return source;
}

export function About() {
  const text = useText();
  const source = useSource();
  return (
    <Page title="about.title">
      <p data-testid="core-version">{text("version.number", { version: VERSION })}</p>
      <p>{text("about.licence", { name: productName })}</p>
      <p>
        <StandaloneLink href={source}>{text("about.source")}</StandaloneLink>
      </p>
      <p>
        <StandaloneLink to="/server-knows">{text("serverKnows.title")}</StandaloneLink>
      </p>
    </Page>
  );
}
