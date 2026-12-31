import { useText } from "../language";
import { NothingYet } from "../parts/NothingYet";
import { Page } from "../parts/Page";

export function Chores() {
  const text = useText();
  return (
    <Page title="chores.title">
      <NothingYet>{text("chores.empty")}</NothingYet>
    </Page>
  );
}
