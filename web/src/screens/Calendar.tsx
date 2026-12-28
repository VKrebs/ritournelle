import { useText } from "../language";
import { Page } from "../parts/Page";

export function Calendar() {
  const text = useText();
  return (
    <Page title="calendar.title">
      <p>{text("calendar.empty")}</p>
    </Page>
  );
}
