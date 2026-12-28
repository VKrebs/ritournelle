import { Link } from "../parts/Link";
import { productName } from "../product";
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
    </header>
  );
}
