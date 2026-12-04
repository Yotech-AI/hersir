// A place the web app doesn't show, on a phone (GA-398; design/hersir-phone.md P14, GA-321): a card's link in a chat, and
// every other address but the chat's. The web app's sentence (GA-396), word for word, what to open it in, and Back to the
// chat. P14's "needs a wider screen than a phone's" and "or at app.hersir.dev in a computer's browser" are left out: the
// web app shows only the Chief's chat at every width.
import { Monitor } from "lucide-react";
import type { Route } from "../../router";
import { ON_A_COMPUTER } from "../../lib/webApp";
import { BackButton, PhoneTopBar } from "./PhoneChat";
import { goBack } from "./back";

/** `host`: the computer the web app works with. */
export function PhoneOnComputer({ route, host }: { route: Route; host: string | null }) {
  // a card by its id (GA-12), anything else as "This"
  const what = route.page === "task" && route.id ? route.id : "This";
  return (
    <>
      <PhoneTopBar left={<BackButton />} title="" />
      <div className="phone-island">
        <div className="phone-elsewhere" role="status">
          <Monitor className="icon lg" />
          <p className="t-section">{ON_A_COMPUTER}</p>
          <span>{host ? `${what} opens in Hersir on ${host}.` : `${what} opens in Hersir on your computer.`}</span>
          <a className="btn" href="#/chat" onClick={(e) => { e.preventDefault(); goBack({ page: "chat" }); }}>Back to the chat</a>
        </div>
      </div>
    </>
  );
}
