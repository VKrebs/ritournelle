import { Link } from "../parts/Link";
import { productName } from "../product";
import { DisplaySwitch } from "./DisplaySwitch";
import styles from "./Header.module.css";

export function Header() {
  return (
    <header className={styles.header}>
      {/* The mark of the one handwritten text that is neither a heading nor a member's name. */}
      <span data-product-name="">
        <Link to="/" className={styles.product}>
          {productName}
        </Link>
      </span>
      {/* The switch of a phone. The one of a computer is after the navigation. */}
      <span className={styles.display}>
        <DisplaySwitch />
      </span>
    </header>
  );
}
