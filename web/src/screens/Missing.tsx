import { useText } from "../language";
import { Link } from "../parts/Link";
import { Page } from "../parts/Page";
import styles from "./Missing.module.css";

/** What an address without a screen shows, such as an old bookmark. */
export function Missing() {
  const text = useText();
  return (
    <Page title="missing.title">
      <p>
        <Link to="/" className={styles.back}>
          {text("today.title")}
        </Link>
      </p>
    </Page>
  );
}
