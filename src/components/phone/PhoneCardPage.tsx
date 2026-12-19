// HT-151: a card's page on a phone (#/task/<id>), where a card's block and its link in a chat go (design/pwa-2/README.md,
// *Words that change*: a card's link opens the card's page, B2). Card 9 builds the page itself; until then it shows the
// card's id, its title and its column, with Back. The address may name the card by its identifier (HT-129, as the chat's
// blocks link it) or by its internal id (as a link in a message opens it): the computer gives the card either way.
import { getTask, itemId } from "../../api";
import { useData } from "../../lib/useData";
import { BackButton, PhoneTopBar } from "./PhoneChat";

/** A card's identifier as written (GA-12), not its internal id. */
const IDENTIFIER = /^[A-Za-z][A-Za-z0-9]*-\d+$/;

/** `id`: the card's identifier or its internal id. */
export function PhoneCardPage({ id }: { id: string }) {
  const card = useData(() => (IDENTIFIER.test(id) ? itemId("task", id) : Promise.resolve(id)).then(getTask), [id]);
  const t = card.data;
  return (
    <>
      <PhoneTopBar left={<BackButton />} title={t?.identifier ?? (IDENTIFIER.test(id) ? id.toUpperCase() : "")} />
      <div className="phone-island">
        <div className="phone-card-page">
          {card.error ? <p className="pcp-note" role="alert">{card.error}</p>
            : t && <>
              <h2 className="pcp-title">{t.title}</h2>
              <p className="pcp-column">{t.stateName}</p>
            </>}
        </div>
      </div>
    </>
  );
}
