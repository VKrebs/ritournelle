import { Link } from "../parts/Link";
import { productName } from "../product";
import { DisplaySwitch } from "./DisplaySwitch";
import styles from "./Header.module.css";
import { Today } from "./Today";

export function Header() {
  return (
    <header className={styles.header}>
      <div className={styles.brand}>
        {/* The mark of the one handwritten text that is neither a heading nor a member's name. */}
        <span data-product-name="">
          <Link to="/" className={styles.product}>
            {productName}
          </Link>
        </span>
        <span className={styles.date}>
          <Today />
        </span>
      </div>
      {/* The switch of a phone. The one of a computer is after the navigation. */}
      <span className={styles.display}>
        <DisplaySwitch />
      </span>
    </header>
  );
}
