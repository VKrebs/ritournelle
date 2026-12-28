import { useText } from "../language";
import { Page } from "../parts/Page";

export function Chores() {
  const text = useText();
  return (
    <Page title="chores.title">
      <p>{text("chores.empty")}</p>
    </Page>
  );
}
