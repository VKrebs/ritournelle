import { useText } from "../language";
import { Page } from "../parts/Page";

export function Today() {
  const text = useText();
  return (
    <Page title="today.title">
      <p>{text("today.empty")}</p>
    </Page>
  );
}
