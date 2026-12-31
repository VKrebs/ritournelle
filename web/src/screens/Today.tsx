import { useText } from "../language";
import { NothingYet } from "../parts/NothingYet";
import { Page } from "../parts/Page";

export function Today() {
  const text = useText();
  return (
    <Page title="today.title">
      <NothingYet>{text("today.empty")}</NothingYet>
    </Page>
  );
}
