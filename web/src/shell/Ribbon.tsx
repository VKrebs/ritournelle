import styles from "./Ribbon.module.css";

/** Three chalks that run together into one line: a drawing, which says nothing. */
export function Ribbon() {
  return (
    <svg
      className={styles.ribbon}
      viewBox="0 40 1280 170"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <path
        className={styles.first}
        d="M0 78C65 78 65 52 130 52S195 88 260 88 325 60 390 60 455 80 520 80C590 80 590 146 660 146L660 149C590 149 590 132 520 132 455 132 455 122 390 122S325 134 260 134 195 116 130 116 65 126 0 126Z"
      />
      <path
        className={styles.second}
        d="M0 129C65 129 65 119 130 119S195 137 260 137 325 125 390 125 455 135 520 135C590 135 590 149 660 149L660 151C590 151 590 168 520 168 455 168 455 180 390 180S325 166 260 166 195 170 130 170 65 166 0 166Z"
      />
      <path
        className={styles.third}
        d="M0 169C65 169 65 173 130 173S195 169 260 169 325 183 390 183 455 171 520 171C590 171 590 151 660 151L660 154C590 154 590 198 520 198 455 198 455 214 390 214S325 190 260 190 195 206 130 206 65 194 0 194Z"
      />
      <path className={styles.line} d="M650 150H1280" />
    </svg>
  );
}
