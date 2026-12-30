// The household itself, a part of Household: its name, who belongs to it, and what of that could
// not be read.
import type { Household } from "../keeper";
import { type TextName, useText } from "../language";
import styles from "./Members.module.css";

/** One sentence for each kind of thing that cannot be read. The list shows which member it is. */
function unreadTexts({ unread, members }: Household): TextName[] {
  const texts = unread.map(({ of }) =>
    of === null
      ? "household.unreadSettings"
      : members.some(({ id }) => id === of)
        ? "household.unreadMember"
        : "household.unreadFormer",
  );
  return [...new Set(texts)];
}

export function Members({ household }: { household: Household }) {
  const text = useText();
  const { name, members, me } = household;
  return (
    <section className={styles.household}>
      {/* What people wrote is marked, as no language file has it. */}
      {name === null ? <h2>{text("household.notReadable")}</h2> : <h2 data-written="">{name}</h2>}
      <ul className={styles.members}>
        {members.map((member) => (
          <li key={member.id} className={styles.member}>
            {member.name === null ? (
              <span>{text("household.notReadable")}</span>
            ) : (
              <span className={styles.name} data-member="" data-written="">
                {member.name}
              </span>
            )}{" "}
            {member.id === me && <span className={styles.about}>{text("household.you")}</span>}{" "}
            {member.manager && <span className={styles.about}>{text("household.manager")}</span>}
          </li>
        ))}
      </ul>
      {unreadTexts(household).map((unread) => (
        <p key={unread}>{text(unread)}</p>
      ))}
    </section>
  );
}
