import type { Text } from "../language";
import { Link } from "./Link";
import styles from "./StandaloneLink.module.css";

/** `to` is an address of the app, `href` one of another site, which opens in a new tab. */
type Props = { children: Text } & ({ to: string } | { href: string });

/** A link that stands alone, not in a sentence: it is a control, with the size of one. */
export function StandaloneLink(props: Props) {
  if ("to" in props) {
    return (
      <Link to={props.to} className={styles.link}>
        {props.children}
      </Link>
    );
  }
  return (
    // The other site does not learn the address of this server.
    <a href={props.href} className={styles.link} target="_blank" rel="noreferrer">
      {props.children}
    </a>
  );
}
