import { useText } from "../language";
import styles from "./AppLinks.module.css";
import { StandaloneLink } from "./StandaloneLink";

/** The way to the pages about the app itself, which are not in the navigation. */
export function AppLinks() {
  const text = useText();
  return (
    <div className={styles.links}>
      <StandaloneLink to="/about">{text("about.title")}</StandaloneLink>
      <StandaloneLink to="/server-knows">{text("serverKnows.title")}</StandaloneLink>
    </div>
  );
}
