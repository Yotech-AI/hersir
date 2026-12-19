// A place the web app doesn't show, on a phone (GA-398; design/hersir-phone.md P14, GA-321): every address but the chat's.
// HT-151: a card's page opens on the phone (PhoneCardPage); its changes and screenshots (#/task/<id>/changes) still come here. The web app's sentence (GA-396), word for word, what to open it in, and Back to the
// chat. P14's "needs a wider screen than a phone's" and "or at app.hersir.dev in a computer's browser" are left out: the
// web app shows only the Chief's chat at every width.
import { Monitor } from "lucide-react";
import { Icon } from "../../web/Icon";
import { getTask } from "../../api";
import type { Route } from "../../router";
import { useData } from "../../lib/useData";
import { ON_A_COMPUTER } from "../../lib/webApp";
import { BackButton, PhoneTopBar } from "./PhoneChat";
import { goBack } from "./back";

/** A card's identifier as written (GA-12), not its internal id. */
const IDENTIFIER = /^[A-Za-z][A-Za-z0-9]*-\d+$/;

/** `host`: the computer the web app works with. */
export function PhoneOnComputer({ route, host }: { route: Route; host: string | null }) {
  const id = route.page === "task" && route.id ? route.id : null;
  // a card's link opens its internal id: the computer gives its identifier (GA-12), as the chat's link shows it
  const card = useData(() => (id && !IDENTIFIER.test(id) ? getTask(id).then((t) => t.identifier) : Promise.resolve(null)), [id]);
  const asking = !!id && !IDENTIFIER.test(id) && card.data === null && !card.error;
  const what = !id ? "This" : IDENTIFIER.test(id) ? id : card.data || "This";
  return (
    <>
      <PhoneTopBar left={<BackButton />} title="" />
      <div className="phone-island">
        <div className="phone-elsewhere" role="status">
          <Icon icon={Monitor} size={22} />
          <p className="t-section">{ON_A_COMPUTER}</p>
          {/* the line waits for the card's identifier rather than say This first */}
          <span>{asking ? " " : host ? `${what} opens in Hersir on ${host}.` : `${what} opens in Hersir on your computer.`}</span>
          <a className="btn" href="#/chat" onClick={(e) => { e.preventDefault(); goBack({ page: "chat" }); }}>Back to the chat</a>
        </div>
      </div>
    </>
  );
}
