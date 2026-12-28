import { useAddress } from "../address";
import { useText } from "../language";
import { Link } from "../parts/Link";
import { screens } from "../screens";
import styles from "./Navigation.module.css";

/** The areas of the app: in the header on a computer, at the bottom of a phone. */
export function Navigation() {
  const text = useText();
  const address = useAddress();
  return (
    <nav className={styles.navigation}>
      {screens
        .filter((screen) => screen.area)
        .map(({ path, title }) => (
          <Link key={path} to={path} current={path === address} className={styles.area}>
            {text(title)}
          </Link>
        ))}
    </nav>
  );
}
