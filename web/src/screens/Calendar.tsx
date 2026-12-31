import { useText } from "../language";
import { NothingYet } from "../parts/NothingYet";
import { Page } from "../parts/Page";

export function Calendar() {
  const text = useText();
  return (
    <Page title="calendar.title">
      <NothingYet>{text("calendar.empty")}</NothingYet>
    </Page>
  );
}
