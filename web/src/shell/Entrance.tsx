import { type FirstStart as Start, stepTitles, useFirstStart } from "../first-start";
import { languages, useFormats, useLanguage, useText } from "../language";
import { languagesByName } from "../names";
import { Link } from "../parts/Link";
import { Select } from "../parts/Select";
import { StandaloneLink } from "../parts/StandaloneLink";
import { Waiting } from "../parts/Waiting";
import { productName } from "../product";
import { screens } from "../screens";
import { Emptied } from "../screens/Emptied";
import { FirstStart } from "../screens/FirstStart";
import { KeysLeft } from "../screens/KeysLeft";
import { NotReached } from "../screens/NotReached";
import { SignIn } from "../screens/SignIn";
import type { Session } from "../session";
import { useTabTitle } from "./arrival";
import { DisplaySwitch } from "./DisplaySwitch";
import styles from "./Entrance.module.css";
import { Notices } from "./Notices";
import { Ribbon } from "./Ribbon";

type Before = Exclude<Session, { at: "signedIn" }>;

/**
 * What everyone sees who is not signed in, or of whom it is not known yet: the way in at every
 * address, but for the pages that need no account.
 */
export function Entrance({ address, session }: { address: string; session: Before }) {
  // Here, so that it outlasts a look at one of the open pages.
  const start = useFirstStart(session.at === "new");
  const page = screens.find((screen) => screen.open && screen.path === address);
  return (
    <div className={styles.entrance}>
      <header className={styles.top}>
        {/* The mark of the one handwritten text that is neither a heading nor a member's name. */}
        <span data-product-name="">
          <Link to="/" className={styles.product}>
            {productName}
          </Link>
        </span>
        <span className={styles.choices}>
          <LanguageChoice />
          <DisplaySwitch />
        </span>
      </header>
      {page === undefined ? (
        <WayIn session={session} start={start} />
      ) : (
        <OpenPage {...page} isNew={session.at === "new"} />
      )}
      <Ribbon />
    </div>
  );
}

/** The languages by their own names, for someone who cannot read the one on the screen. */
function LanguageChoice() {
  const text = useText();
  const { language } = useFormats();
  const [chosen, choose] = useLanguage();
  return (
    <Select
      label={text("household.language")}
      quiet
      options={languagesByName(languages, language).map(({ code, name }) => ({
        value: code,
        label: name,
        lang: code,
      }))}
      value={chosen ?? language}
      onChange={choose}
    />
  );
}

type Open = Pick<(typeof screens)[number], "title" | "Screen"> & { isNew: boolean };

function OpenPage({ title, Screen, isNew }: Open) {
  const text = useText();
  useTabTitle(text(title));
  return (
    <>
      <Notices />
      <p className={styles.back}>
        <StandaloneLink to="/">{text(isNew ? "start.backTo" : "signIn.back")}</StandaloneLink>
      </p>
      <Screen />
    </>
  );
}

const tabTitles = {
  asking: null,
  unknown: "server.notReached",
  signedOut: "signIn.action",
  keysLeft: "signOut.keysLeft",
} as const;

function WayIn({ session, start }: { session: Before; start: Start }) {
  const text = useText();
  // Without HTTPS nobody can sign in, whatever the server says: so nothing is awaited.
  const shown = window.isSecureContext
    ? session
    : { at: "signedOut" as const, why: null, telling: false };
  const emptied = shown.at === "new" && shown.emptied && !start.anew;
  const title = emptied
    ? "start.emptiedTitle"
    : shown.at === "new"
      ? stepTitles[start.step - 1]
      : tabTitles[shown.at];
  useTabTitle(title ? text(title) : null);
  return (
    <>
      <Notices onWayIn />
      {shown.at === "asking" && (
        <main className={styles.asking}>
          <Waiting>{text("server.waiting")}</Waiting>
        </main>
      )}
      {shown.at === "unknown" && <NotReached failure={shown.failure} trying={shown.again} />}
      {shown.at === "new" &&
        (emptied ? <Emptied onBeginAnew={start.beginAnew} /> : <FirstStart start={start} />)}
      {shown.at === "signedOut" && <SignIn why={shown.why} telling={shown.telling} />}
      {shown.at === "keysLeft" && <KeysLeft />}
      {/* The pages about the app itself, which everyone may read before they sign in. */}
      <div className={styles.pages}>
        <StandaloneLink to="/about">{text("about.title")}</StandaloneLink>
        <StandaloneLink to="/server-knows">{text("serverKnows.title")}</StandaloneLink>
      </div>
    </>
  );
}
