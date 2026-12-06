// Dati dimostrativi per i quattro enti d'esempio (dopo `ops/cargo.sh run -- db:seed examples`): li riempie
// con l'API, come farebbe la segreteria, così valgono tutte le regole (posti, listini, ricevute).
// Nomi, indirizzi ed email sono inventati. Uso, dalla radice con l'API accesa: npm run demo
import fs from "node:fs";

const env = Object.fromEntries(
  fs
    .readFileSync(new URL("../.env", import.meta.url), "utf8")
    .split("\n")
    .filter((l) => /^[A-Z_]+=/.test(l))
    .map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]),
);
const apiPort = (process.env.BIND ?? env.BIND ?? "127.0.0.1:3110")
  .split(":")
  .pop();

// sempre gli stessi dati a ogni giro
let seed = 7;
const rand = () => ((seed = (seed * 16807) % 2147483647) - 1) / 2147483646;
const pick = (list) => list[Math.floor(rand() * list.length)];

const FIRST_M = [
  "Marco",
  "Luca",
  "Andrea",
  "Matteo",
  "Davide",
  "Paolo",
  "Stefano",
  "Simone",
  "Riccardo",
  "Alessandro",
  "Fabio",
  "Nicola",
];
const FIRST_F = [
  "Giulia",
  "Chiara",
  "Sara",
  "Francesca",
  "Elena",
  "Martina",
  "Laura",
  "Valentina",
  "Silvia",
  "Anna",
  "Federica",
  "Paola",
];
const KIDS_M = [
  "Leonardo",
  "Tommaso",
  "Edoardo",
  "Gabriele",
  "Pietro",
  "Filippo",
  "Giovanni",
  "Lorenzo",
  "Mattia",
  "Diego",
];
const KIDS_F = [
  "Sofia",
  "Aurora",
  "Ginevra",
  "Alice",
  "Emma",
  "Giorgia",
  "Beatrice",
  "Vittoria",
  "Matilde",
  "Ludovica",
];
const LAST = [
  "Rossi",
  "Bianchi",
  "Ferrari",
  "Colombo",
  "Ricci",
  "Marino",
  "Greco",
  "Bruno",
  "Gallo",
  "Conti",
  "Costa",
  "Giordano",
  "Mancini",
  "Rizzo",
  "Lombardi",
  "Moretti",
  "Barbieri",
  "Fontana",
  "Santoro",
  "Mariani",
  "Rinaldi",
  "Caruso",
  "Ferri",
  "Fabbri",
];
const STREETS = [
  "Via Roma",
  "Via Garibaldi",
  "Via Mazzini",
  "Via Verdi",
  "Piazza della Chiesa",
  "Via dei Tigli",
  "Via Manzoni",
];

async function session(slug) {
  const base = `http://${slug}.localhost:${apiPort}/api`;
  const login = await fetch(`${base}/auth/login`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      email: env.DEV_SEED_EMAIL,
      password: env.DEV_SEED_PASSWORD,
    }),
  });
  const cookie = (login.headers.get("set-cookie") ?? "").split(";")[0];
  if (!login.ok || !cookie)
    throw new Error(
      `accesso a ${slug}: ${login.status} (c'è l'ente? lo crea ops/cargo.sh run -- db:seed examples)`,
    );
  return async (method, path, body) => {
    const res = await fetch(base + path, {
      method,
      headers: { cookie, "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await res.text();
    if (!res.ok)
      throw new Error(
        `${slug}: ${method} ${path} → ${res.status} ${text.slice(0, 300)}`,
      );
    return text ? JSON.parse(text) : null;
  };
}

/** Persone, unità, soci: quel che serve a tutti gli enti. */
function people(api) {
  const used = new Set();
  const name = (firsts) => {
    for (;;) {
      const n = [pick(firsts), pick(LAST)];
      if (!used.has(n.join(" "))) return used.add(n.join(" ")) && n;
    }
  };
  const address = () => ({
    street: `${pick(STREETS)} ${1 + Math.floor(rand() * 60)}`,
    postal_code: "37060",
    city: "Colle Alto",
    province: "VR",
  });
  return {
    async adult(born = 1960 + Math.floor(rand() * 35)) {
      const [first, last] = name(rand() < 0.5 ? FIRST_M : FIRST_F);
      const p = await api("POST", "/persons", {
        first_name: first,
        last_name: last,
        birth_date: `${born}-0${1 + Math.floor(rand() * 9)}-1${Math.floor(rand() * 9)}`,
        email: `${first}.${last}@esempio.invalid`.toLowerCase(),
        phone: `+39 34${Math.floor(rand() * 10)} ${String(1000000 + Math.floor(rand() * 8999999))}`,
        ...address(),
      });
      return { id: p.id, first, last };
    },
    /** Un figlio con un genitore (stesso cognome), tutore con tutti i permessi. */
    async child(bornFrom, bornTo) {
      const parent = await this.adult(1975 + Math.floor(rand() * 15));
      const born = bornFrom + Math.floor(rand() * (bornTo - bornFrom + 1));
      const first = pick(rand() < 0.5 ? KIDS_M : KIDS_F);
      const kid = await api("POST", "/persons", {
        first_name: first,
        last_name: parent.last,
        birth_date: `${born}-0${1 + Math.floor(rand() * 9)}-2${Math.floor(rand() * 8)}`,
        ...address(),
      });
      await api("POST", "/guardianships", {
        guardian_id: parent.id,
        ward_id: kid.id,
        kind: "parent",
        can_view: true,
        can_enroll: true,
        can_pay: true,
        receives_communications: true,
        can_sign: true,
      });
      return { id: kid.id, first, last: parent.last, parent };
    },
  };
}

async function basics(api, units) {
  const structure = await api("GET", "/structure");
  const entity = structure.legal_entities[0].id;
  const made = {};
  for (const [code, name, type] of units) {
    const unitType =
      structure.unit_types.find((t) => t.code === type)?.id ??
      structure.unit_types[0]?.id;
    made[code] = (
      await api("POST", "/units", {
        code,
        name,
        legal_entity_id: entity,
        unit_type_id: unitType,
        active: true,
      })
    ).id;
  }
  // la stagione in corso: le offerte ci stanno dentro e si copiano nella prossima
  await api("POST", "/seasons", {
    code: "2026/27",
    starts_on: "2026-09-01",
    ends_on: "2027-08-31",
    status: "open",
  });
  const socio = (await api("GET", "/membership-types")).find(
    (t) => t.code === "socio",
  ).id;
  const member = (person, admitted = "2026-01-20") =>
    api("POST", "/memberships", {
      legal_entity_id: entity,
      person_id: person,
      membership_type_id: socio,
      category: "ordinario",
      admitted_on: admitted,
      admission_ref: "Delibera del consiglio direttivo",
    });
  const types = Object.fromEntries(
    (await api("GET", "/offer-types")).map((t) => [t.code, t.id]),
  );
  return { entity, units: made, member, types };
}

async function offer(
  api,
  {
    code,
    name,
    type,
    unit,
    price,
    capacity,
    starts = "2026-09-14",
    ends = "2027-06-05",
  },
) {
  const season = (await api("GET", "/seasons")).find(
    (s) => s.starts_on <= starts && starts <= s.ends_on,
  );
  const o = await api("POST", "/offers", {
    code,
    name,
    offer_type_id: type,
    section_id: unit,
    season_id: season?.id ?? null,
    status: "published",
    starts_on: starts,
    ends_on: ends,
    capacity,
  });
  await api("PUT", `/offers/${o.id}/prices`, [
    {
      code: "quota",
      label: "Quota annuale",
      amount_cents: price,
      revenue_nature: "specific_consideration",
    },
  ]);
  return o.id;
}

/** Iscrizione; pagata in contanti dal tutore (o da sé) se `paid`. */
async function enroll(
  api,
  offerId,
  person,
  { paid = false, payer = person, choices } = {},
) {
  const e = await api("POST", `/offers/${offerId}/enrollments`, {
    person_id: person,
    ...(choices ? { choices } : {}),
  });
  if (paid) {
    const charges = await api("GET", `/persons/${person}/charges`);
    const open = charges
      .filter((c) => !c.cancelled)
      .flatMap((c) => c.installments)
      .filter((i) => !i.cancelled && i.amount_cents > i.paid_cents);
    const amount = open.reduce((s, i) => s + i.amount_cents - i.paid_cents, 0);
    if (amount > 0)
      await api("POST", "/payments", {
        payer_person_id: payer,
        method: "cash",
        amount_cents: amount,
        received_on: "2026-10-05",
        installment_ids: open.map((i) => i.id),
      });
  }
  return e.id;
}

async function board(api, entity, officers) {
  const cd = await api("PUT", "/bodies", {
    code: "cd",
    name: "Consiglio direttivo",
    body_type: "board",
    legal_entity_id: entity,
  });
  for (const [person, role] of officers)
    await api("POST", "/offices", {
      body_id: cd.id,
      person_id: person,
      role,
      term_ends_on: "2028-12-31",
    });
  await api("PUT", "/bodies", {
    code: "assemblea",
    name: "Assemblea dei soci",
    body_type: "assembly",
    legal_entity_id: entity,
  });
}

const everyDay = (from, to) =>
  Object.fromEntries(
    ["mo", "tu", "we", "th", "fr", "sa", "su"].map((d) => [d, [[from, to]]]),
  );

async function sport() {
  const api = await session("esempio-sport");
  const p = people(api);
  const { entity, units, member, types } = await basics(api, [
    ["calcio", "Calcio", "sezione-sportiva"],
    ["tennis", "Tennis", "sezione-sportiva"],
    ["pallavolo", "Pallavolo", "sezione-sportiva"],
  ]);
  const courses = [
    [
      "calcio-pulcini",
      "Calcio Pulcini (2017–2018)",
      "squadra",
      "calcio",
      28000,
      22,
      [2017, 2018],
    ],
    [
      "calcio-esordienti",
      "Calcio Esordienti (2014–2015)",
      "squadra",
      "calcio",
      32000,
      22,
      [2014, 2015],
    ],
    [
      "tennis-ragazzi",
      "Scuola tennis ragazzi",
      "corso",
      "tennis",
      35000,
      12,
      [2012, 2017],
    ],
    [
      "tennis-adulti",
      "Tennis adulti (sera)",
      "corso",
      "tennis",
      30000,
      8,
      null,
    ],
    [
      "volley-u14",
      "Pallavolo Under 14 femminile",
      "squadra",
      "pallavolo",
      30000,
      16,
      [2012, 2013],
    ],
    ["minivolley", "Minivolley", "corso", "pallavolo", 22000, 18, [2016, 2018]],
  ];
  for (const [code, name, type, unit, price, capacity, years] of courses) {
    const id = await offer(api, {
      code,
      name,
      type: types[type],
      unit: units[unit],
      price,
      capacity,
    });
    for (let i = 0; i < (years ? 6 : 4); i++) {
      const who = years ? await p.child(...years) : await p.adult();
      await enroll(api, id, who.id, {
        paid: i % 3 !== 2,
        payer: who.parent?.id ?? who.id,
      });
    }
  }
  const officers = [];
  for (let i = 0; i < 8; i++) {
    const a = await p.adult();
    await member(a.id);
    officers.push(a.id);
  }
  await board(api, entity, [
    [officers[0], "president"],
    [officers[1], "vice_president"],
    [officers[2], "secretary"],
    [officers[3], "treasurer"],
    [officers[4], "councillor"],
  ]);
  // campi prenotabili a ore, con la tariffa serale
  const fields = [
    ["campo-calcio-5", "Campo da calcio a 5", "calcio", 6000, 8000],
    ["tennis-1", "Campo da tennis 1", "tennis", 1500, 2000],
    ["tennis-2", "Campo da tennis 2", "tennis", 1500, 2000],
    ["palestra", "Palestra", "pallavolo", 3000, 4000],
  ];
  const booker = await p.adult();
  for (const [code, name, unit, day, evening] of fields) {
    const space = await api("POST", "/spaces", {
      section_id: units[unit],
      code,
      name,
    });
    await api("PUT", `/spaces/${space.id}/booking-settings`, {
      bookable: true,
      party_min: 1,
      party_max: code.startsWith("tennis") ? 4 : 12,
      opening_hours: everyDay("08:00", "23:00"),
      booking_rules: { slot_minutes: 60, hold_minutes: 15 },
      rates: [
        {
          code: "sera",
          label: "Sera",
          pricing_mode: "per_slot",
          amount_cents: evening,
          from_time: "18:00:00",
        },
        {
          code: "giorno",
          label: "Giorno",
          pricing_mode: "per_slot",
          amount_cents: day,
        },
      ],
    });
    for (const at of ["2026-11-06T19:00:00+01:00", "2026-11-07T10:00:00+01:00"])
      await api("POST", "/bookings", {
        space_id: space.id,
        person_id: booker.id,
        starts_at: at,
        party_size: 2,
      });
  }
  return "Polisportiva: 3 discipline, 6 corsi e squadre con 32 iscritti, 4 campi prenotabili, consiglio direttivo";
}

async function banda() {
  const api = await session("esempio-banda");
  const p = people(api);
  const { entity, units, member, types } = await basics(api, [
    ["banda", "Banda", "gruppo-musicale"],
    ["scuola", "Scuola di musica", "scuola-di-musica"],
  ]);
  const musicians = [];
  for (let i = 0; i < 16; i++) {
    const a = await p.adult(1955 + Math.floor(rand() * 45));
    await member(a.id, i < 10 ? "2019-02-10" : "2025-11-15");
    musicians.push(a.id);
  }
  await board(api, entity, [
    [musicians[0], "president"],
    [musicians[1], "vice_president"],
    [musicians[2], "secretary"],
    [musicians[3], "treasurer"],
    [musicians[4], "councillor"],
    [musicians[5], "councillor"],
  ]);
  // inventario: strumenti a bene singolo, divise a quantità per taglia
  await api("PUT", "/asset-categories", {
    code: "strumenti",
    name: "Strumenti",
    mode: "item",
  });
  await api("PUT", "/asset-categories", {
    code: "divise",
    name: "Giacche della divisa",
    mode: "stock",
    variant_list: "taglie-divisa",
  });
  const instruments = [
    [
      "Clarinetto in Si bemolle",
      "Yamaha",
      "YCL-255",
      6,
      65000,
      ["custodia", "bocchino", "fascetta"],
    ],
    ["Flauto traverso", "Yamaha", "YFL-212", 3, 55000, ["custodia", "panno"]],
    [
      "Tromba in Si bemolle",
      "Bach",
      "TR-300",
      4,
      60000,
      ["custodia", "bocchino"],
    ],
    [
      "Sassofono contralto",
      "Jupiter",
      "JAS-500",
      2,
      90000,
      ["custodia", "bocchino", "tracolla"],
    ],
    [
      "Trombone tenore",
      "Yamaha",
      "YSL-154",
      2,
      70000,
      ["custodia", "bocchino"],
    ],
    ["Rullante", "Pearl", "MJ-1450", 2, 25000, ["bacchette", "supporto"]],
  ];
  const assets = {};
  for (const [name, brand, model, count, value, accessories] of instruments)
    for (let i = 0; i < count; i++) {
      const a = await api("POST", "/assets", {
        name,
        category: "strumenti",
        section_id: units.scuola,
        serial_number: `${model}-${1000 + Math.floor(rand() * 9000)}`,
        location: i % 2 ? "Armadio A" : "Armadio B",
        status: "available",
        condition: "good",
        details: { marca: brand, modello: model, accessori: accessories },
        value_cents: value,
        acquisition: {
          kind: i % 3 ? "purchase" : "donation",
          supplier: i % 3 ? "Strumenti Musicali Rossi" : "Famiglia Conti",
          date: "2023-05-10",
        },
      });
      (assets[name] ??= []).push([a.id, accessories]);
    }
  for (const [size, qty] of [
    ["44", 4],
    ["46", 6],
    ["48", 8],
    ["50", 6],
    ["52", 3],
  ])
    await api("PUT", "/asset-stocks", {
      category: "divise",
      section_id: units.banda,
      variant: size,
      location: "Magazzino",
      quantity_total: qty,
    });
  // scuola di musica: lezioni individuali per strumento e teoria collettiva; agli allievi lo strumento a noleggio
  const school = [
    ["clarinetto", "Corso di clarinetto", "Clarinetto in Si bemolle", 5],
    ["flauto", "Corso di flauto traverso", "Flauto traverso", 3],
    ["tromba", "Corso di tromba", "Tromba in Si bemolle", 3],
    ["sassofono", "Corso di sassofono", "Sassofono contralto", 2],
    ["percussioni", "Corso di percussioni", "Rullante", 2],
  ];
  const theory = await offer(api, {
    code: "teoria",
    name: "Teoria e solfeggio",
    type: types["corso-collettivo"],
    unit: units.scuola,
    price: 15000,
    capacity: 20,
  });
  let students = 0;
  for (const [code, name, instrument, count] of school) {
    const id = await offer(api, {
      code,
      name,
      type: types.lezione,
      unit: units.scuola,
      price: 45000,
      capacity: 8,
    });
    await api("PUT", `/offers/${id}/loan-kit`, { categories: ["strumenti"] });
    for (let i = 0; i < count; i++) {
      const kid = await p.child(2011, 2017);
      const enrollment = await enroll(api, id, kid.id, {
        paid: i % 2 === 0,
        payer: kid.parent.id,
      });
      await enroll(api, theory, kid.id);
      students++;
      // i primi hanno lo strumento della banda, gli altri compaiono fra i kit da consegnare
      const free = assets[instrument]?.[i];
      if (free && i < count - 1)
        await api("POST", "/asset-loans", {
          asset_id: free[0],
          person_id: kid.id,
          kind: "rental",
          enrollment_id: enrollment,
          due_on: "2027-06-30",
          accessories: free[1],
          deposit_cents: 5000,
        });
    }
  }
  return `Banda: 16 soci musicisti, consiglio direttivo e assemblea, scuola di musica con ${students} allievi, ${Object.values(assets).flat().length} strumenti (in parte a noleggio) e 27 giacche della divisa`;
}

async function aps() {
  const api = await session("esempio-aps");
  const p = people(api);
  const { entity, units, member } = await basics(api, [
    ["eventi", "Eventi e manifestazioni", "area"],
    ["cultura", "Cultura e gite", "area"],
  ]);
  const members = [];
  for (let i = 0; i < 24; i++) {
    const a = await p.adult();
    await member(a.id, i < 15 ? "2024-02-01" : "2026-03-12");
    members.push(a);
  }
  await board(api, entity, [
    [members[0].id, "president"],
    [members[1].id, "vice_president"],
    [members[2].id, "secretary"],
    [members[3].id, "treasurer"],
    [members[4].id, "councillor"],
  ]);
  const day = (d, from, to) => [
    {
      starts_at: `2026-${d}T${from}:00+01:00`,
      ends_at: `2026-${d}T${to}:00+01:00`,
      address: "Piazza del Municipio, Colle Alto",
    },
  ];
  const events = [
    // senza prenotazione: si viene e basta
    {
      code: "sagra-castagna",
      name: "Sagra della castagna",
      section_id: units.eventi,
      access: "public",
      dates: day("11-15", "10:00", "22:00"),
      ticket_types: [],
      description:
        "Caldarroste, vin brulé e mercatino in piazza. Ingresso libero, senza prenotazione.",
    },
    // prenotazione libera con posti contati
    {
      code: "concerto-avvento",
      name: "Concerto d'Avvento",
      section_id: units.cultura,
      access: "public",
      dates: day("12-13", "20:45", "22:30"),
      ticket_types: [
        {
          code: "posto",
          name: "Posto a sedere",
          price_cents: 0,
          capacity: 150,
        },
      ],
      description:
        "Coro e orchestra in chiesa parrocchiale. Ingresso gratuito su prenotazione.",
    },
    // a pagamento, con i dati di ogni partecipante
    {
      code: "cena-sociale",
      name: "Cena sociale di fine anno",
      section_id: units.eventi,
      access: "public",
      dates: day("12-19", "20:00", "23:30"),
      ticket_types: [
        { code: "adulti", name: "Adulti", price_cents: 2800, capacity: 90 },
        {
          code: "bambini",
          name: "Bambini fino a 12 anni",
          price_cents: 1200,
          capacity: 30,
        },
      ],
      form: {
        attendees: true,
        fields: [
          {
            key: "intolleranze",
            label: "Allergie o intolleranze",
            type: "text",
            scope: "attendee",
          },
        ],
      },
    },
    // solo per i soci
    {
      code: "gita-verona",
      name: "Gita ai mercatini di Verona",
      section_id: units.cultura,
      access: "members",
      dates: day("12-06", "08:00", "19:00"),
      ticket_types: [
        {
          code: "soci",
          name: "Quota soci (pullman e guida)",
          price_cents: 3500,
          capacity: 50,
        },
      ],
    },
  ];
  for (const e of events)
    await api("POST", "/events", { status: "published", ...e });
  const list = await api("GET", "/events");
  const typeOf = (code, i = 0) =>
    list.find((e) => e.code === code).ticket_types[i].id;
  for (const m of members.slice(0, 8))
    await api("POST", `/ticket-types/${typeOf("cena-sociale")}/tickets`, {
      holder_name: `${m.first} ${m.last}`,
      email: `${m.first}.${m.last}@esempio.invalid`.toLowerCase(),
      quantity: 1,
      payment_method: "cash",
      attendees: [{ first_name: m.first, last_name: m.last, answers: {} }],
    });
  for (const m of members.slice(8, 14))
    await api("POST", `/ticket-types/${typeOf("concerto-avvento")}/tickets`, {
      holder_name: `${m.first} ${m.last}`,
      quantity: 2,
      payment_method: "free",
    });
  return "APS: 24 soci, consiglio e assemblea, 4 eventi (sagra senza prenotazione, concerto gratuito su prenotazione, cena a pagamento con i dati dei partecipanti, gita solo soci) con biglietti già venduti";
}

async function oratorio() {
  const api = await session("esempio-oratorio");
  const p = people(api);
  const { units, types } = await basics(api, [
    ["catechismo", "Catechismo", "attivita-oratorio"],
    ["grest", "Grest", "attivita-oratorio"],
  ]);
  const classes = [
    ["cat-2el", "Catechismo 2ª elementare", 2018],
    ["cat-3el", "Catechismo 3ª elementare (Prima Comunione)", 2017],
    ["cat-4el", "Catechismo 4ª elementare", 2016],
    ["cat-5el", "Catechismo 5ª elementare", 2015],
    ["cat-1me", "Catechismo 1ª media (Cresima)", 2014],
  ];
  const kids = [];
  for (const [code, name, year] of classes) {
    const id = await offer(api, {
      code,
      name,
      type: types.catechismo,
      unit: units.catechismo,
      price: 1500,
      capacity: 25,
      starts: "2026-10-04",
      ends: "2027-05-23",
    });
    for (let i = 0; i < 5; i++) {
      const kid = await p.child(year, year);
      await enroll(api, id, kid.id, {
        paid: i % 2 === 0,
        payer: kid.parent.id,
      });
      kids.push(kid);
    }
  }
  // grest: quattro settimane, un laboratorio a settimana, mai lo stesso due volte; danza vuole due settimane di fila
  const grest = await offer(api, {
    code: "grest-2027",
    name: "Grest 2027",
    type: types.grest,
    unit: units.grest,
    price: 0,
    capacity: 80,
    starts: "2027-06-14",
    ends: "2027-07-09",
  });
  const weeks = [
    ["s1", "14–18 giugno"],
    ["s2", "21–25 giugno"],
    ["s3", "28 giugno – 2 luglio"],
    ["s4", "5–9 luglio"],
  ];
  const labs = [
    ["danza", "Danza"],
    ["cucina", "Cucina"],
    ["teatro", "Teatro"],
    ["calcio", "Calcio"],
    ["arte", "Arte e riciclo"],
  ];
  await api("PUT", `/offers/${grest}/options`, {
    options: [
      {
        code: "settimana",
        label: "Settimane",
        min_choices: 1,
        max_choices: 4,
        choices: weeks.map(([code, label]) => ({
          code,
          label: `Settimana ${label}`,
          price_cents: 4500,
          capacity: 60,
        })),
      },
      {
        code: "laboratorio",
        label: "Laboratorio",
        min_choices: 1,
        max_choices: 1,
        per_choice_of: "settimana",
        no_repeat: true,
        choices: weeks.flatMap(([w]) =>
          labs.map(([code, label]) => ({
            code: `${w}-${code}`,
            label,
            parent: w,
            capacity: 15,
            ...(code === "danza" ? { min_consecutive: 2 } : {}),
          })),
        ),
      },
    ],
  });
  const detail = await api("GET", `/offers/${grest}`);
  const choice = (code) =>
    detail.options.flatMap((o) => o.choices).find((c) => c.code === code).id;
  const plans = [
    [
      ["s1", "danza"],
      ["s2", "danza"],
    ],
    [
      ["s1", "cucina"],
      ["s2", "teatro"],
      ["s3", "calcio"],
    ],
    [
      ["s2", "arte"],
      ["s3", "cucina"],
    ],
    [
      ["s3", "danza"],
      ["s4", "danza"],
    ],
    [
      ["s1", "calcio"],
      ["s2", "arte"],
      ["s3", "teatro"],
      ["s4", "cucina"],
    ],
    [["s4", "teatro"]],
  ];
  let grestKids = 0;
  for (const [i, kid] of kids.slice(0, 18).entries()) {
    const plan = plans[i % plans.length];
    await enroll(api, grest, kid.id, {
      paid: i % 3 !== 0,
      payer: kid.parent.id,
      choices: plan.flatMap(([w, lab]) => [choice(w), choice(`${w}-${lab}`)]),
    });
    grestKids++;
  }
  return `Oratorio: catechismo in 5 classi con ${kids.length} ragazzi, Grest 2027 in 4 settimane con 5 laboratori (danza almeno due settimane di fila) e ${grestKids} iscritti`;
}

for (const [label, fill] of [
  ["sport", sport],
  ["banda", banda],
  ["aps", aps],
  ["oratorio", oratorio],
]) {
  try {
    console.log(await fill());
  } catch (e) {
    console.error(`✗ ${label}: ${e.message}`);
    process.exitCode = 1;
  }
}
