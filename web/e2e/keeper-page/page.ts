// A page without screens, through which the browser tests reach the keeper. `cargo xtask check`
// builds it into `target/keeper-page`. It is never part of the app: xtask refuses an app that has
// the name below.
import { keeper } from "../../src/keeper";

declare global {
  interface Window {
    keeperForTests: typeof keeper;
  }
}

window.keeperForTests = keeper;
