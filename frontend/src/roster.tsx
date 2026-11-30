import { Gameplay } from "./gameplay";
import { display, CharacterInventory } from "./measurements";
import { CharacterLinks } from "./management";
import { Link } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import {
  api,
  type Character,
  type CharacterDetails,
  type Party,
} from "./lib/api";

export function Status({ online }: { online: boolean }) {
  return (
    <span className={online ? "online" : "stale"}>
      {online ? "Online" : "Stale"}
    </span>
  );
}

export function PartyView() {
  const roster = useQuery({
    queryKey: ["party"],
    queryFn: () => api<Party>("/api/party"),
    refetchInterval: 15000,
  });
  if (roster.isPending) return <p role="status">Loading character reports…</p>;
  if (roster.error) return <p role="alert">{roster.error.message}</p>;
  const { online, members, mean_rate, now } = roster.data;
  return (
    <>
      <h1>Party roster</h1>
      {members.length ? (
        <>
          <p className="summary">
            {online} of {members.length} online
            {mean_rate != null && (
              <> · Average {display(Math.round(mean_rate))} XP/min</>
            )}
          </p>
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  {[
                    "Character",
                    "Server",
                    "Status",
                    "Level",
                    "HP",
                    "XP/min",
                    "Camp",
                    "Last report",
                  ].map((col) => (
                    <th key={col}>{col}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {members.map((m) => (
                  <tr key={m.id}>
                    <td>
                      <Link to="/characters/$id" params={{ id: String(m.id) }}>
                        {m.name}
                      </Link>
                    </td>
                    <td>{m.server}</td>
                    <td>
                      <Status online={m.online} />
                    </td>
                    <td>{m.level}</td>
                    <td>
                      {display(m.hp)} / {display(m.hp_max)}
                    </td>
                    <td>
                      {display(
                        m.xp_rate == null ? null : Math.round(m.xp_rate),
                      )}
                    </td>
                    <td>{m.camp ?? "—"}</td>
                    <td>{Math.max(0, now - m.received_at)}s ago</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      ) : (
        <section className="panel empty">
          <h2>Waiting for character reports</h2>
          <p>
            Connect a phBot installation to see its characters here. The roster
            shows the last 24 hours.
          </p>
        </section>
      )}
    </>
  );
}
const groups: Record<string, Record<string, string>> = {
  Character: {
    level: "Level",
    hp: "HP",
    hp_max: "Max HP",
    mp: "MP",
    mp_max: "Max MP",
    dead: "Dead",
    xp: "XP",
    max_xp: "Next level",
    xp_rate: "XP/min",
    sp: "SP",
  },
  Job: {
    job_type: "Type",
    job_name: "Nickname",
    job_level: "Level",
    job_xp: "EXP",
    job_max_xp: "Next level",
  },
  "Equipment and skills": {
    weapon: "Weapon",
    shield: "Shield",
    durability: "Lowest durability",
    masteries: "Masteries",
    buffs: "Active buffs",
  },
  Training: {
    profile: "Profile",
    zone: "Zone",
    x: "X",
    y: "Y",
    camp: "Camp",
    radius: "Radius",
    party_size: "Party size",
    mobs: "Nearby monsters",
  },
  Supplies: {
    gold: "Gold",
    bank_gold: "Storage gold",
    free_slots: "Free slots",
    potions: "Potions",
    scrolls: "Scrolls",
  },
};
export function CharacterView({ id, csrf }: { id: string; csrf: string }) {
  const result = useQuery({
    queryKey: ["character", id],
    queryFn: () =>
      api<CharacterDetails>(`/api/characters/${encodeURIComponent(id)}`),
    refetchInterval: 10000,
    retry: false,
  });
  if (result.isError) return <p role="alert">{result.error.message}</p>;
  if (!result.data) return <p role="status">Loading character…</p>;
  const m: Character = result.data.character;
  return (
    <>
      <Link to="/" className="back">
        ← Party roster
      </Link>
      <p className="eyebrow">
        {m.server}
        {m.role && ` · ${m.role}`}
      </p>
      <h1>{m.name}</h1>
      <p>
        <Status online={m.online} /> · Last report{" "}
        {new Date(m.received_at * 1000).toLocaleString()}
      </p>
      <Link to="/map" search={{ character: m.id }}>
        Open character map
      </Link>
      <div className="columns">
        {Object.entries(groups).map(([heading, fields]) => (
          <section className="panel" key={heading}>
            <h2>{heading}</h2>
            <dl>
              {Object.entries(fields).map(([key, label]) => (
                <div key={key}>
                  <dt>{label}</dt>
                  <dd>{display(m[key])}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
      <Gameplay
        id={id}
        csrf={csrf}
        canWrite={result.data.access !== "read" && m.bot_controls === true}
        online={m.online}
      />
      <CharacterInventory id={id} bag={m.inventory} />
      {result.data.access === "owner" && <CharacterLinks id={id} csrf={csrf} />}
    </>
  );
}
