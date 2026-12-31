import { useText } from "../language";
import { NothingYet } from "../parts/NothingYet";
import { Page } from "../parts/Page";

export function History() {
  const text = useText();
  return (
    <Page title="history.title">
      <NothingYet>{text("history.empty")}</NothingYet>
    </Page>
  );
}
