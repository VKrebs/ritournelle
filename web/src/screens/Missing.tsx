import { useText } from "../language";
import { Page } from "../parts/Page";
import { StandaloneLink } from "../parts/StandaloneLink";

/** What an address without a screen shows, such as an old bookmark. */
export function Missing() {
  const text = useText();
  return (
    <Page title="missing.title">
      <p>
        <StandaloneLink to="/">{text("today.title")}</StandaloneLink>
      </p>
    </Page>
  );
}
