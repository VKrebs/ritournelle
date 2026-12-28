import { useText } from "../language";
import { Page } from "../parts/Page";

export function History() {
  const text = useText();
  return (
    <Page title="history.title">
      <p>{text("history.empty")}</p>
    </Page>
  );
}
