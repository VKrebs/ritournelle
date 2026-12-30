import { useText } from "../language";
import { Page } from "../parts/Page";

/** A server on which nobody has made a household yet. */
export function NewServer() {
  const text = useText();
  return (
    <Page title="server.new">
      <p>{text("server.newHelp")}</p>
    </Page>
  );
}
