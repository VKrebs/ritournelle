import { screens } from "./screens";

export function App() {
  // Until there is a navigation, the app is its first screen.
  const [first] = screens;
  return first && <first.Screen />;
}
