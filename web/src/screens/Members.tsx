// The household itself, a part of Household: its name, who belongs to it, and what of that could
// not be read.
import type { Household, UnreadReason } from "../keeper";
import { type TextName, useText } from "../language";
import styles from "./Members.module.css";

/** What the server gives in place of the right one, or not at all. This device is not to blame. */
const notGiven: readonly UnreadReason[] = ["older", "swapped", "missing"];

/**
 * One sentence for each kind of thing that cannot be read, and at the end what one can do. The list
 * shows which member it is.
 */
function unreadTexts({ unread, members }: Household): TextName[] {
  const texts = unread.map(({ of, why }): TextName => {
    const byServer = notGiven.includes(why);
    if (of === null) {
      return byServer ? "household.notGivenSettings" : "household.unreadSettings";
    }
    if (members.some(({ id }) => id === of)) {
      return byServer ? "household.notGivenMember" : "household.unreadMember";
    }
    return byServer ? "household.notGivenFormer" : "household.unreadFormer";
  });
  if (unread.some(({ why }) => notGiven.includes(why))) {
    texts.push("household.notGivenHelp");
  }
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
