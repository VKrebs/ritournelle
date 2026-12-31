import { useAddress } from "./address";
import { useSession } from "./session";
import { useArrival } from "./shell/arrival";
import { Entrance } from "./shell/Entrance";
import { Shell } from "./shell/Shell";

/** The areas for whoever is signed in, and the way in for everyone else. */
export function App() {
  const session = useSession();
  const address = useAddress();
  useArrival(session.at, address);
  return session.at === "signedIn" ? (
    <Shell address={address} session={session} />
  ) : (
    <Entrance address={address} session={session} />
  );
}
