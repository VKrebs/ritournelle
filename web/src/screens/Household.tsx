import { type Display, useDisplay } from "../display";
import { type TextName, useLanguage, useLanguageNames, useText } from "../language";
import { AppLinks } from "../parts/AppLinks";
import { Choices } from "../parts/Choices";
import { Page } from "../parts/Page";
import { SignOut } from "../parts/SignOut";
import { Waiting } from "../parts/Waiting";
import { useSession } from "../session";
import { Formats } from "./Formats";
import styles from "./Household.module.css";
import { Members } from "./Members";

/** For the moment in which this screen gives way to the sign-in screen. */
const closed = { household: null, opening: false, failure: null };

const displays: readonly { display: Display; name: TextName }[] = [
  { display: "dark", name: "display.blackboard" },
  { display: "light", name: "display.whiteboard" },
  { display: "device", name: "device.same" },
];

export function Household() {
  const text = useText();
  const session = useSession();
  const { household, opening, failure } = session.at === "signedIn" ? session : closed;
  const languages = useLanguageNames();
  const [chosen, setLanguage] = useLanguage();
  const [display, setDisplay] = useDisplay();
  return (
    <Page title="household.title">
      <div className={styles.narrow}>
        {household === null ? (
          opening && <Waiting>{text("household.opening")}</Waiting>
        ) : (
          <Members household={household} />
        )}
      </div>
      <Choices
        legend={text("household.language")}
        name="language"
        options={[...languages, { value: "", label: text("device.same") }]}
        value={chosen ?? ""}
        onChange={(code) => setLanguage(code || null)}
      />
      <Formats />
      <Choices
        legend={text("household.appearance")}
        name="display"
        options={displays.map(({ display, name }) => ({ value: display, label: text(name) }))}
        value={display}
        onChange={setDisplay}
      />
      {/* If the household did not open, the notice above has it already. */}
      {failure === null && (
        <div className={styles.narrow}>
          <SignOut />
        </div>
      )}
      <AppLinks />
    </Page>
  );
}
