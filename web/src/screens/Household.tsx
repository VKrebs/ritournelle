import { type Display, useDisplay } from "../display";
import { languages, type TextName, useFormats, useLanguage, useText } from "../language";
import { languagesByName } from "../names";
import { Choices } from "../parts/Choices";
import { Page } from "../parts/Page";
import { StandaloneLink } from "../parts/StandaloneLink";
import { Formats } from "./Formats";
import styles from "./Household.module.css";

const displays: readonly { display: Display; name: TextName }[] = [
  { display: "dark", name: "display.blackboard" },
  { display: "light", name: "display.whiteboard" },
  { display: "device", name: "display.device" },
];

export function Household() {
  const text = useText();
  const { language } = useFormats();
  const [chosen, setLanguage] = useLanguage();
  const [display, setDisplay] = useDisplay();
  return (
    <Page title="household.title">
      <p>{text("household.empty")}</p>
      <Choices
        legend={text("household.language")}
        name="language"
        options={[
          ...languagesByName(languages, language).map(({ code, name }) => ({
            value: code,
            label: name,
            lang: code,
          })),
          { value: "", label: text("display.device") },
        ]}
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
      {/* The pages about the app itself, which is why they are not in the navigation. */}
      <div className={styles.pages}>
        <StandaloneLink to="/about">{text("about.title")}</StandaloneLink>
        <StandaloneLink to="/server-knows">{text("serverKnows.title")}</StandaloneLink>
      </div>
    </Page>
  );
}
