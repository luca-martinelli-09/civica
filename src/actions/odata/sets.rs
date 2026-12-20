//! Gli insiemi di contabilità, documenti fiscali, prenotazioni, rapporti, RASD e registri: quasi
//! tutti partono da una sottoquery (`source`), la stessa delle pagine dove c'è già.

use super::catalog::{
    BASE, Dynamic, Entity, Field,
    Kind::{Bool, Date, Money, Number, Text},
    LANG, codes, f, many, one,
};
use crate::permissions::{INJURY_MANAGE, LEDGER_MANAGE, PAYMENT_RECORD};

/// I documenti nell'ordine dei registri: ricevute, erogazioni liberali, fatture, note di credito.
const DOCUMENT_KINDS: &[(&str, &str)] = &[
    ("receipt", "Ricevuta"),
    ("donation_receipt", "Ricevuta per erogazione liberale"),
    ("invoice", "Fattura"),
    ("credit_note", "Nota di credito"),
];

/// La serie come si legge: `fe` è quella delle note di credito elettroniche.
const SERIES: &str = "case {t}.series when 'fe' then 'elettroniche' else {t}.series end";

/// Ogni movimento della prima nota (`ledger::MOVEMENTS`).
fn movements() -> String {
    format!(
        "select app_tenant() as tenant_id, m.source || ':' || m.source_id || ':' || m.amount_cents as id, m.* from ({}) m",
        crate::actions::ledger::MOVEMENTS.replace("$1", LANG)
    )
}

/// Le detrazioni di ogni ricevuta per pagante, beneficiario e regola, tolti gli storni: una riga
/// per entità e una per tutte insieme (il tetto della regola vale sulla somma, quindi le righe di
/// più entità non si possono sommare dopo).
fn tax_deductions() -> String {
    format!(
        "select app_tenant() as tenant_id, concat_ws(':', g.year, g.rule, g.legal_entity_id, g.payer_person_id, g.payer_tax_code, g.beneficiary_tax_code, g.payer, g.beneficiary) as id,
                g.*, least(g.paid_cents, g.cap_cents) as deductible_cents
         from (select d.year, x.rule, coalesce(r.name_i18n ->> {LANG}, r.name_i18n ->> 'it') as rule_name, r.legal_ref,
                      d.legal_entity_id, grouping(d.legal_entity_id) = 1 as combined, p.payer_person_id,
                      d.data -> 'person' ->> 'full_name' as payer, d.data -> 'person' ->> 'tax_code' as payer_tax_code,
                      coalesce(d.data -> 'beneficiary' ->> 'full_name', d.data -> 'person' ->> 'full_name') as beneficiary,
                      coalesce(d.data -> 'beneficiary' ->> 'tax_code', d.data -> 'person' ->> 'tax_code') as beneficiary_tax_code,
                      round(sum(x.amount::numeric * k.kept / d.total_cents))::bigint as paid_cents, r.cap_cents,
                      string_agg(distinct document_label(d.series, d.year, d.number), ', ') as receipts
               from fiscal_document d
               join payment p on p.tenant_id = d.tenant_id and p.id = d.payment_id
               cross join lateral (select d.total_cents + coalesce(sum(n.total_cents), 0) as kept from fiscal_document n
                                   where n.related_document_id = d.id and n.kind = 'credit_note') k
               cross join lateral jsonb_to_recordset(coalesce(d.data -> 'deductions', '[]')) as x(rule text, amount bigint)
               join platform.tax_rule r on r.code = x.rule
               where d.kind in ('receipt', 'donation_receipt') and k.kept > 0
               group by grouping sets ((1, 2, 3, 4, d.legal_entity_id, 7, 8, 9, 10, 11, r.cap_cents), (1, 2, 3, 4, 7, 8, 9, 10, 11, r.cap_cents))) g"
    )
}

/// Il consenso di ogni persona per ogni entità e tipo: l'ultimo atto per giorno della firma, con
/// lo stato (`revoked` se c'era un consenso prima, altrimenti `denied`).
fn consents() -> String {
    "select x.person_id || ':' || x.legal_entity_id || ':' || x.kind as id, x.*,
            case when x.granted then 'granted' when x.ever_granted then 'revoked' else 'denied' end as status,
            case
              when rule.id is null then 'missing'
              when not x.granted then case when x.ever_granted then 'revoked' else 'denied' end
              when p.birth_date is null or extract(year from age((now() at time zone 'Europe/Rome')::date, p.birth_date)) >= coalesce(rule.self_consent_age,18)
                then case when x.given_by_person_id is null then 'granted' else 'to_confirm' end
              when rule.guardian_signature_rule = 'both' and exists (
                select 1 from guardianship g join person guardian on guardian.id = g.guardian_id
                where g.ward_id=x.person_id and g.can_sign and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                  and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)
                  and not exists (
                    select 1 from consent yes join notice ny on ny.id=yes.notice_id
                    where yes.person_id=x.person_id and ny.legal_entity_id=x.legal_entity_id and ny.kind=x.kind
                    and yes.granted and yes.given_by_person_id=g.guardian_id and not exists (
                      select 1 from consent no_act join notice nn on nn.id=no_act.notice_id
                      where no_act.person_id=x.person_id and nn.legal_entity_id=x.legal_entity_id and nn.kind=x.kind
                      and not no_act.granted and (no_act.given_on,no_act.recorded_at,no_act.id) > (yes.given_on,yes.recorded_at,yes.id)
                    )
                  )
              ) then 'pending_signature'
              else 'granted' end as effective_status
     from (select c.tenant_id, c.person_id, n.legal_entity_id, n.kind, n.version, n.locale, c.granted, c.given_on,
                  c.channel, c.given_by_person_id, c.declaration, c.document_id, c.note, c.recorded_at,
                  bool_or(c.granted) over w as ever_granted,
                  row_number() over (w order by c.given_on desc, c.recorded_at desc, c.id desc) as last
           from consent c join notice n on n.tenant_id = c.tenant_id and n.id = c.notice_id
           window w as (partition by c.person_id, n.legal_entity_id, n.kind)) x
     join person p on p.id=x.person_id
     left join lateral (
        select n.id,n.self_consent_age,n.guardian_signature_rule from notice n
        where n.legal_entity_id=x.legal_entity_id and n.kind=x.kind and n.published_at is not null and n.retired_at is null
        order by (n.locale=coalesce(p.preferred_locale,'it')) desc, n.locale limit 1
     ) rule on true
     where x.last = 1"
        .to_owned()
}

/// Le sezioni e la riga dell'ente, per gli incassi senza sezione; anche i codici di una
/// ripartizione la cui sezione non c'è più, perché il totale torni.
fn revenue_sections() -> String {
    format!(
        "select tenant_id, id::text as id, code, coalesce(name_i18n ->> {LANG}, name_i18n ->> 'it', code) as name from section
         union all select app_tenant(), '', null, 'Ente'
         union all select distinct c.tenant_id, s ->> 'section', s ->> 'section', 'Ente'
         from charge c cross join lateral jsonb_array_elements(case when jsonb_typeof(c.section_split) = 'array' then c.section_split else '[]' end) s
         where s ->> 'section' is not null
           and not exists (select 1 from section k where k.tenant_id = c.tenant_id and k.code = s ->> 'section')"
    )
}

/// Le quote degli incassi per sezione (`section_revenue::by_split`): ogni importo su una rata va
/// alla sezione dell'addebito o si divide per la sua ripartizione, col resto alla quota più grande
/// (a parità, l'ultima).
fn section_revenues() -> String {
    "select q.tenant_id, q.allocation || ':' || q.n as id, q.section, q.legal_entity_id, q.received_on,
            q.part + case when row_number() over (partition by q.allocation order by q.share desc, q.n desc) = 1
                          then q.amount_cents - sum(q.part) over (partition by q.allocation) else 0 end as amount_cents
     from (select a.tenant_id, a.payment_id || ':' || a.installment_id as allocation, a.amount_cents, p.legal_entity_id,
                  p.received_on, w.n, w.share, w.section, a.amount_cents * w.share / 10000 as part
           from payment_allocation a
           join payment p on p.tenant_id = a.tenant_id and p.id = a.payment_id
           join installment i on i.tenant_id = a.tenant_id and i.id = a.installment_id
           join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
           left join section s on s.tenant_id = c.tenant_id and s.id = c.section_id
           cross join lateral (
               select e.n, e.v ->> 'section' as section, coalesce((e.v ->> 'share_bp')::bigint, 0) as share
               from jsonb_array_elements(case when jsonb_typeof(c.section_split) = 'array' then c.section_split else '[]' end) with ordinality e(v, n)
               union all
               select 1, s.code, 10000 where jsonb_typeof(c.section_split) is distinct from 'array') w
           where p.status = 'succeeded') q"
        .into()
}

/// Le serie dell'anno per entità e tipo, coi numeri saltati e le date fuori ordine.
fn fiscal_series() -> String {
    "select d.tenant_id, concat_ws(':', d.legal_entity_id, d.kind, d.series, d.year) as id, d.legal_entity_id, d.kind, d.series, d.year,
            min(d.number) as starts_at,
            coalesce(string_agg(case when d.number - 1 = d.previous + 1 then (d.previous + 1)::text
                                     else (d.previous + 1) || '-' || (d.number - 1) end, ', ' order by d.number)
                     filter (where d.number > d.previous + 1), 'nessuno') as missing,
            count(*) filter (where d.issued_on < d.previous_on) as out_of_order
     from (select f.*, lag(f.number) over w as previous, lag(f.issued_on) over w as previous_on
           from fiscal_document f
           window w as (partition by f.tenant_id, f.legal_entity_id, f.kind, f.series, f.year order by f.number)) d
     group by d.tenant_id, d.legal_entity_id, d.kind, d.series, d.year"
        .into()
}

/// Le prenotazioni con chi prenota e il dovuto di chi prenota e dei partecipanti.
fn bookings() -> String {
    format!(
        "select b.tenant_id, b.id, b.space_id, b.person_id, b.status, b.party_size, b.code, b.answers, b.attendees, b.rate_applied,
                (b.starts_at at time zone 'UTC') at time zone 'Europe/Rome' as starts_at,
                (b.ends_at at time zone 'UTC') at time zone 'Europe/Rome' as ends_at,
                concat_ws(' ', p.first_name, p.last_name) as person_name,
                coalesce((select sum({}) from charge c where c.id in {}), 0)::bigint as amount_cents
         from booking b join person p on p.tenant_id = b.tenant_id and p.id = b.person_id",
        crate::booking_shares::TOTAL,
        crate::booking_shares::CHARGES_OF
    )
}

/// Una riga per partecipante indicato nella prenotazione, una sola se non ce ne sono.
fn booking_participants() -> String {
    "select b.tenant_id, b.id || ':' || lpad(coalesce(a.n, 0)::text, 6, '0') as id, b.id as booking_id,
            (a.v ->> 'first_name') || ' ' || (a.v ->> 'last_name') as name, a.v -> 'answers' as answers
     from booking b
     left join lateral jsonb_array_elements(b.attendees) with ordinality a(v, n) on true"
        .into()
}

/// I rapporti con l'ente e, come nel registro dei volontari, gli incarichi da volontario dello staff.
fn relationships() -> String {
    let name = crate::actions::relationships::NAME.replace("$1", LANG);
    format!(
        "select r.tenant_id, r.id, r.person_id, r.relationship_type_id, r.section_id,
                (select {name} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as kind,
                (select {name} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section,
                r.valid_from, r.valid_to, r.note, r.custom, false as volunteer_engagement
         from person_relationship r
         union all
         select g.tenant_id, g.id, g.person_id, null, null, 'Incarico da volontario', null, g.valid_from, g.valid_to, null, '{{}}'::jsonb, true
         from engagement g where g.classification = 'volunteer'"
    )
}

/// Gli incarichi dello staff (`staff::ENGAGEMENTS`).
fn engagements() -> String {
    format!(
        "select g.tenant_id, x.*, g.rasd_notified_on from ({}) x join engagement g on g.id = x.id",
        crate::actions::staff::ENGAGEMENTS.replace("$1", LANG)
    )
}

/// Il registro infortuni coi nomi di persona, attività e polizza.
fn injuries() -> String {
    format!(
        "select i.*, p.first_name || ' ' || p.last_name as person_name,
                coalesce(o.name_i18n ->> {LANG}, o.name_i18n ->> 'it') as offer_name, y.insurer || ' ' || y.number as policy_name
         from injury i
         join person p on p.tenant_id = i.tenant_id and p.id = i.person_id and p.deleted_at is null
         left join offer o on o.tenant_id = i.tenant_id and o.id = i.offer_id
         left join insurance_policy y on y.tenant_id = i.tenant_id and y.id = i.insurance_policy_id"
    )
}

/// Le righe del documento, come elenco.
macro_rules! lines {
    () => {
        "jsonb_array_elements(case when jsonb_typeof({t}.lines) = 'array' then {t}.lines else '[]' end)"
    };
}
/// L'imposta di fatture e loro storni, per aliquota e natura come nel riepilogo della fattura
/// (`invoices::summary`); ricevute e loro storni non hanno IVA.
macro_rules! vat {
    () => {
        concat!(
            "(case when {t}.kind = 'invoice' or {t}.series = 'fe' then (select coalesce(sum(v.vat), 0) * case when {t}.total_cents < 0 then -1 else 1 end
                from (select round(sum(coalesce((l ->> 'quantity')::bigint, 1) * (l ->> 'unit_cents')::bigint) * (l ->> 'vat_rate')::numeric / 100) as vat
                      from ", lines!(), " l group by (l ->> 'vat_rate')::numeric, l ->> 'vat_nature') v) end)"
        )
    };
}

pub(super) const ENTITIES: &[Entity] = &[
    Entity {
        name: "consents",
        label: "Consensi",
        root: true,
        source: Some(consents),
        fields: &[
            Field {
                name: "kind",
                label: "Tipo",
                kind: Text,
                sql: "{t}.kind",
                values: &[],
                choices: "select code, coalesce(name_i18n ->> (select default_locale from platform.tenant where id = app_tenant()), name_i18n ->> 'it', code) from consent_kind order by created_at, code",
            },
            codes(
                "status",
                "Stato dell’ultimo atto",
                "{t}.status",
                &[
                    ("granted", "Dato"),
                    ("revoked", "Revocato"),
                    ("denied", "Negato"),
                ],
            ),
            f("granted", "Assenso nell’ultimo atto", Bool, "{t}.granted"),
            codes("effectiveStatus", "Stato effettivo", "{t}.effective_status", &[
                ("granted","Dato"),("revoked","Revocato"),("denied","Negato"),
                ("missing","Mancante"),("pending_signature","In attesa di firma"),("to_confirm","Da confermare")
            ]),
            f("effectiveGranted", "Consenso effettivo", Bool, "({t}.effective_status = 'granted')"),
            f("version", "Versione dell'informativa", Text, "{t}.version"),
            f("locale", "Lingua dell'informativa", Text, "{t}.locale"),
            f("givenOn", "Firmato il", Date, "{t}.given_on"),
            codes(
                "channel",
                "Canale",
                "{t}.channel",
                &[
                    ("desk", "Sportello"),
                    ("paper", "Modulo cartaceo"),
                    ("online", "Portale"),
                    ("online_external", "Modulo web esterno"),
                    ("email", "Email"),
                    ("import", "Da un altro gestionale"),
                    ("paper_import", "Modulo cartaceo importato"),
                ],
            ),
            f("byGuardian", "Dato dal tutore", Bool, "({t}.given_by_person_id is not null)"),
            f("declaration", "Dichiarazione del tutore", Bool, "{t}.declaration"),
            f("hasDocument", "Con il modulo firmato", Bool, "({t}.document_id is not null)"),
            f("note", "Nota", Text, "{t}.note"),
            f(
                "recordedOn",
                "Registrato il",
                Date,
                "(({t}.recorded_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one(
                "guardian",
                "Tutore",
                "persons",
                "{c}.id = {t}.given_by_person_id",
            ),
            one(
                "legalEntity",
                "Ente",
                "legalEntities",
                "{c}.id = {t}.legal_entity_id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "parties",
        label: "Anagrafica",
        root: true,
        table: "party",
        keep: "{t}.deleted_at is null",
        search: &["name", "taxCode", "vatNumber", "email", "phone"],
        fields: &[
            codes(
                "kind",
                "Tipo",
                "{t}.kind",
                &[("person", "Persona"), ("organization", "Organizzazione")],
            ),
            f("name", "Nome", Text, "{t}.display_name"),
            f("taxCode", "Codice fiscale", Text, "{t}.tax_code"),
            f(
                "vatNumber",
                "Partita IVA",
                Text,
                "(select h.vat_number from organization h where h.id = {t}.id)",
            ),
            f("email", "Email", Text, "{t}.email"),
            f("phone", "Telefono", Text, "{t}.phone"),
            f(
                "address",
                "Indirizzo",
                Text,
                "coalesce((select h.address from organization h where h.id = {t}.id), (select nullif(concat_ws(', ', h.street, nullif(concat_ws(' ', h.postal_code, h.city), '')), '') from person h where h.id = {t}.id))",
            ),
            f(
                "birthDate",
                "Nascita",
                Date,
                "(select h.birth_date from person h where h.id = {t}.id)",
            ),
            f(
                "member",
                "Socio",
                Bool,
                "(exists (select 1 from membership h where h.party_id = {t}.id and h.ended_on is null))",
            ),
            f(
                "createdOn",
                "Inserito il",
                Date,
                "(({t}.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
            f("archived", "Archiviato", Bool, "({t}.archived_at is not null)"),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.id"),
            one(
                "organization",
                "Organizzazione",
                "organizations",
                "{c}.id = {t}.id",
            ),
            many(
                "memberships",
                "Soci",
                "memberships",
                "{c}.party_id = {t}.id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "movements",
        label: "Prima nota",
        root: true,
        source: Some(movements),
        permission: LEDGER_MANAGE,
        search: &["counterpart", "description"],
        fields: &[
            f("day", "Data", Date, "{t}.day"),
            f("account", "Conto", Text, "{t}.cash_account_name"),
            codes(
                "method",
                "Metodo",
                "{t}.method",
                &[
                    ("cash", "Contanti"),
                    ("bank_transfer", "Bonifico"),
                    ("pos", "POS"),
                    ("card", "Carta online"),
                    ("paypal", "PayPal"),
                    ("check", "Assegno"),
                    ("voucher", "Voucher"),
                    ("sepa_debit", "Addebito SEPA"),
                    ("other", "Altro"),
                ],
            ),
            f(
                "inflow",
                "Entrate",
                Money,
                "(case when not {t}.transfer and {t}.amount_cents > 0 then {t}.amount_cents end / 100.0)",
            ),
            f(
                "outflow",
                "Uscite",
                Money,
                "(case when not {t}.transfer and {t}.amount_cents < 0 then -{t}.amount_cents end / 100.0)",
            ),
            f(
                "transfer",
                "Giroconto",
                Money,
                "(case when {t}.transfer then {t}.amount_cents end / 100.0)",
            ),
            f("counterpart", "Controparte", Text, "{t}.counterpart"),
            f("description", "Descrizione", Text, "{t}.description"),
            f("nature", "Natura dell'entrata", Text, "{t}.nature"),
            f("sections", "Sezione", Text, "{t}.sections"),
            f(
                "costCenterName",
                "Centro di costo",
                Text,
                "{t}.cost_center_name",
            ),
            f(
                "tagNames",
                "Tag",
                Text,
                "array_to_string({t}.tags, ', ')",
            ),
            f(
                "reportLines",
                "Voce modello D",
                Text,
                "{t}.report_lines",
            ),
            codes(
                "source",
                "Origine",
                "{t}.source",
                &[
                    ("payment", "Incasso"),
                    ("payment_fee", "Commissione"),
                    ("refund", "Rimborso"),
                    ("compensation", "Compenso"),
                    ("expense_claim", "Rimborso spese"),
                    ("expense", "Spesa"),
                    ("cash_entry", "Movimento a mano"),
                    ("cash_transfer", "Giroconto"),
                ],
            ),
            codes(
                "direction",
                "Direzione",
                "case when {t}.transfer then 'transfer' when {t}.amount_cents > 0 then 'in' else 'out' end",
                &[
                    ("in", "Entrata"),
                    ("out", "Uscita"),
                    ("transfer", "Giroconto"),
                ],
            ),
            f(
                "amount",
                "Importo con segno",
                Money,
                "({t}.amount_cents / 100.0)",
            ),
            f(
                "absoluteAmount",
                "Importo senza segno",
                Money,
                "(abs({t}.amount_cents) / 100.0)",
            ),
            f(
                "matched",
                "Abbinato all'estratto conto",
                Bool,
                "(exists (select 1 from bank_transaction h
                   where ({t}.source = 'payment' and h.payment_id = {t}.source_id)
                      or ({t}.source = 'expense' and h.expense_id = {t}.source_id)
                      or ({t}.source = 'cash_entry' and h.cash_entry_id = {t}.source_id)
                      or ({t}.source = 'cash_transfer' and h.cash_transfer_id = {t}.source_id)))",
            ),
            f(
                "hasDocument",
                "Con ricevuta o fattura",
                Bool,
                "({t}.source = 'payment' and exists (select 1 from fiscal_document h where h.payment_id = {t}.source_id and h.kind <> 'credit_note'))",
            ),
            f(
                "partyId",
                "Identificativo del soggetto",
                Text,
                "{t}.party_id::text",
            ),
        ],
        navs: &[
            one(
                "legalEntity",
                "Ente",
                "legalEntities",
                "{c}.id = {t}.legal_entity_id",
            ),
            one(
                "cashAccount",
                "Conto di cassa o banca",
                "cashAccounts",
                "{c}.id = {t}.cash_account_id",
            ),
            one(
                "costCenter",
                "Centro di costo",
                "costCenters",
                "{c}.id = {t}.cost_center_id",
            ),
            many("tags", "Tag", "tags", "{c}.id = any({t}.tag_ids)"),
            many(
                "categories",
                "Voci d'entrata",
                "revenueCategories",
                "{c}.code = any({t}.category_codes)",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "taxDeductions",
        label: "Detrazioni",
        root: true,
        source: Some(tax_deductions),
        search: &["payer", "payerTaxCode", "beneficiary", "beneficiaryTaxCode"],
        fields: &[
            f("year", "Anno", Number, "{t}.year"),
            f("payer", "Pagante", Text, "{t}.payer"),
            f(
                "payerTaxCode",
                "Codice fiscale pagante",
                Text,
                "{t}.payer_tax_code",
            ),
            f("beneficiary", "Beneficiario", Text, "{t}.beneficiary"),
            f(
                "beneficiaryTaxCode",
                "Codice fiscale beneficiario",
                Text,
                "{t}.beneficiary_tax_code",
            ),
            f("rule", "Detrazione", Text, "{t}.rule_name"),
            f("ruleCode", "Codice della detrazione", Text, "{t}.rule"),
            f("legalRef", "Riferimento", Text, "{t}.legal_ref"),
            f("paid", "Pagato", Money, "({t}.paid_cents / 100.0)"),
            f(
                "deductible",
                "Detraibile",
                Money,
                "({t}.deductible_cents / 100.0)",
            ),
            f("receipts", "Ricevute", Text, "{t}.receipts"),
            // si sceglie sempre: senza, ogni detrazione esce due volte
            codes(
                "scope",
                "Somma",
                "case when {t}.combined then 'all' else 'entity' end",
                &[
                    ("all", "Di tutte le entità insieme"),
                    ("entity", "Di ogni entità"),
                ],
            ),
        ],
        navs: &[one(
            "legalEntity",
            "Ente",
            "legalEntities",
            "{c}.id = {t}.legal_entity_id",
        )],
        ..BASE
    },
    Entity {
        name: "revenueSections",
        label: "Incassi per sezione",
        root: true,
        source: Some(revenue_sections),
        permission: PAYMENT_RECORD,
        search: &["name", "code"],
        fields: &[
            f("name", "Sezione", Text, "{t}.name"),
            f("code", "Codice", Text, "{t}.code"),
            f(
                "noSection",
                "Senza sezione (dell'ente)",
                Bool,
                "({t}.code is null)",
            ),
        ],
        navs: &[many(
            "revenues",
            "Quote incassate",
            "sectionRevenues",
            "{c}.section is not distinct from {t}.code",
        )],
        ..BASE
    },
    Entity {
        name: "sectionRevenues",
        label: "Quote incassate",
        source: Some(section_revenues),
        permission: PAYMENT_RECORD,
        fields: &[
            f("receivedOn", "Data", Date, "{t}.received_on"),
            f("amount", "Importo", Money, "({t}.amount_cents / 100.0)"),
        ],
        navs: &[one(
            "legalEntity",
            "Ente",
            "legalEntities",
            "{c}.id = {t}.legal_entity_id",
        )],
        ..BASE
    },
    Entity {
        name: "fiscalDocuments",
        label: "Ricevute e fatture",
        root: true,
        table: "fiscal_document",
        permission: PAYMENT_RECORD,
        search: &["number", "recipient", "taxCode", "vatNumber", "description"],
        fields: &[
            codes("kind", "Tipo", "{t}.kind", DOCUMENT_KINDS),
            f("series", "Serie", Text, SERIES),
            f("year", "Anno", Number, "{t}.year"),
            f(
                "number",
                "Numero",
                Text,
                "case {t}.kind when 'credit_note' then 'NC' else '' end || document_label({t}.series, {t}.year, {t}.number)",
            ),
            f(
                "progressive",
                "Numero nella serie",
                Number,
                "{t}.number",
            ),
            f("issuedOn", "Data", Date, "{t}.issued_on"),
            f(
                "recipient",
                "Intestatario",
                Text,
                "nullif(coalesce({t}.recipient ->> 'full_name', {t}.recipient ->> 'name'), '')",
            ),
            f(
                "taxCode",
                "Codice fiscale",
                Text,
                "nullif({t}.recipient ->> 'tax_code', '')",
            ),
            f(
                "vatNumber",
                "Partita IVA",
                Text,
                "nullif({t}.recipient ->> 'vat_number', '')",
            ),
            f(
                "description",
                "Descrizione",
                Text,
                concat!(
                    "coalesce((select string_agg(l ->> 'description', '; ' order by n) from ",
                    lines!(),
                    " with ordinality e(l, n)), '')"
                ),
            ),
            codes(
                "method",
                "Pagamento",
                "(select h.method from payment h where h.id = {t}.payment_id)",
                &[
                    ("cash", "contanti"),
                    ("bank_transfer", "bonifico"),
                    ("pos", "POS"),
                    ("check", "assegno"),
                    ("card", "carta"),
                    ("paypal", "PayPal"),
                    ("sepa_debit", "addebito SEPA"),
                    ("voucher", "altro"),
                    ("credit", "altro"),
                    ("other", "altro"),
                ],
            ),
            f(
                "taxable",
                "Imponibile",
                Money,
                concat!("(({t}.total_cents - ", vat!(), ") / 100.0)"),
            ),
            f("vat", "IVA", Money, concat!("(", vat!(), " / 100.0)")),
            f("total", "Totale", Money, "({t}.total_cents / 100.0)"),
            f(
                "relatedTo",
                "Riferito a",
                Text,
                "(select document_label(h.series, h.year, h.number) from fiscal_document h where h.id = {t}.related_document_id)",
            ),
        ],
        navs: &[
            one(
                "legalEntity",
                "Ente",
                "legalEntities",
                "{c}.id = {t}.legal_entity_id",
            ),
            one(
                "payment",
                "Incasso",
                "payments",
                "{c}.id = {t}.payment_id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "fiscalSeries",
        label: "Serie di ricevute e fatture",
        root: true,
        source: Some(fiscal_series),
        permission: PAYMENT_RECORD,
        search: &["series"],
        fields: &[
            codes("kind", "Tipo", "{t}.kind", DOCUMENT_KINDS),
            f("series", "Serie", Text, SERIES),
            f("year", "Anno", Number, "{t}.year"),
            f(
                "startsAt",
                "Primo numero dell'anno",
                Number,
                "{t}.starts_at",
            ),
            f("missing", "Numeri mancanti", Text, "{t}.missing"),
            f(
                "outOfOrder",
                "Date non in ordine",
                Number,
                "{t}.out_of_order",
            ),
        ],
        navs: &[
            one(
                "legalEntity",
                "Ente",
                "legalEntities",
                "{c}.id = {t}.legal_entity_id",
            ),
            many(
                "documents",
                "Documenti",
                "fiscalDocuments",
                "{c}.legal_entity_id = {t}.legal_entity_id and {c}.kind = {t}.kind and {c}.series = {t}.series and {c}.year = {t}.year",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "bookings",
        label: "Prenotazioni",
        root: true,
        source: Some(bookings),
        permission: PAYMENT_RECORD,
        search: &["personName", "code"],
        dynamic: Some(Dynamic::Booking),
        fields: &[
            f("date", "Data", Date, "{t}.starts_at::date"),
            f(
                "startTime",
                "Inizio",
                Text,
                "to_char({t}.starts_at, 'HH24:MI')",
            ),
            f("endTime", "Fine", Text, "to_char({t}.ends_at, 'HH24:MI')"),
            // una prenotazione che finisce a mezzanotte non tocca il giorno dopo
            f(
                "lastDate",
                "Ultimo giorno",
                Date,
                "({t}.ends_at - interval '1 microsecond')::date",
            ),
            f("personName", "Chi prenota", Text, "{t}.person_name"),
            f("partySize", "Persone", Number, "{t}.party_size"),
            f(
                "rates",
                "Tariffe",
                Text,
                "coalesce((select string_agg((l ->> 'quantity') || ' × ' || (l ->> 'label'), ', ' order by n)
                  from jsonb_array_elements(case when jsonb_typeof({t}.rate_applied -> 'lines') = 'array' then {t}.rate_applied -> 'lines' else '[]' end) with ordinality e(l, n)), '')",
            ),
            codes(
                "status",
                "Stato",
                "{t}.status",
                &[
                    ("held", "Da pagare"),
                    ("pending", "In attesa di conferma"),
                    ("confirmed", "Confermata"),
                    ("waitlist", "In lista d'attesa"),
                    ("rejected", "Rifiutata"),
                    ("cancelled", "Annullata"),
                    ("no_show", "Non presentato"),
                ],
            ),
            f(
                "standing",
                "In piedi (né annullata né rifiutata)",
                Bool,
                "({t}.status not in ('cancelled', 'rejected'))",
            ),
            f("amount", "Importo", Money, "({t}.amount_cents / 100.0)"),
            f("code", "Codice", Text, "{t}.code"),
        ],
        navs: &[
            one("space", "Spazio", "spaces", "{c}.id = {t}.space_id"),
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            many(
                "participants",
                "Partecipanti",
                "bookingParticipants",
                "{c}.booking_id = {t}.id and {c}.name is not null",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "bookingParticipants",
        label: "Partecipanti alle prenotazioni",
        root: true,
        source: Some(booking_participants),
        permission: PAYMENT_RECORD,
        search: &["name", "booking/personName"],
        dynamic: Some(Dynamic::Attendee),
        fields: &[f("name", "Partecipante", Text, "{t}.name")],
        navs: &[one(
            "booking",
            "Prenotazione",
            "bookings",
            "{c}.id = {t}.booking_id",
        )],
        ..BASE
    },
    Entity {
        name: "relationships",
        label: "Rapporti",
        root: true,
        source: Some(relationships),
        search: &["person/lastName", "person/firstName", "person/taxCode", "kind"],
        dynamic: Some(Dynamic::Relationship),
        fields: &[
            f("kind", "Rapporto", Text, "{t}.kind"),
            f("sectionName", "Sezione", Text, "{t}.section"),
            f("validFrom", "Dal", Date, "{t}.valid_from"),
            f("validTo", "Al", Date, "{t}.valid_to"),
            f("note", "Note", Text, "{t}.note"),
            f(
                "active",
                "In corso oggi",
                Bool,
                "({t}.valid_from <= ((now() at time zone 'Europe/Rome')::date) and coalesce({t}.valid_to >= ((now() at time zone 'Europe/Rome')::date), true))",
            ),
            f(
                "volunteerEngagement",
                "Incarico da volontario dello staff",
                Bool,
                "{t}.volunteer_engagement",
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one(
                "type",
                "Tipo di rapporto",
                "relationshipTypes",
                "{c}.id = {t}.relationship_type_id",
            ),
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
        ],
        ..BASE
    },
    Entity {
        name: "engagements",
        label: "Incarichi dello staff",
        root: true,
        source: Some(engagements),
        search: &["person/lastName", "person/firstName", "person/taxCode", "role"],
        fields: &[
            codes(
                "classification",
                "Inquadramento",
                "{t}.classification",
                crate::actions::rasd::CLASSIFICATIONS,
            ),
            f("role", "Mansione", Text, "{t}.role_label"),
            f("sectionName", "Sezione", Text, "{t}.section_name"),
            f("validFrom", "Data inizio", Date, "{t}.valid_from"),
            f("validTo", "Data fine", Date, "{t}.valid_to"),
            codes(
                "ratePer",
                "Compenso",
                "({t}.rate ->> 'kind')",
                &[
                    ("hourly", "a ora"),
                    ("per_lesson", "a lezione"),
                    ("flat", "forfettario"),
                ],
            ),
            f(
                "rateAmount",
                "Importo",
                Money,
                "(({t}.rate ->> 'amount_cents')::bigint / 100.0)",
            ),
            f(
                "rasdNotifiedOn",
                "Comunicato al RASD il",
                Date,
                "{t}.rasd_notified_on",
            ),
            f(
                "rasdNotified",
                "Comunicato al RASD",
                Bool,
                "({t}.rasd_notified_on is not null)",
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
            many(
                "seasonsCovered",
                "Stagioni coperte",
                "seasons",
                "{t}.valid_from <= {c}.ends_on and ({t}.valid_to is null or {t}.valid_to >= {c}.starts_on)",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "injuries",
        label: "Registro infortuni",
        root: true,
        source: Some(injuries),
        permission: INJURY_MANAGE,
        search: &["personName", "description", "place", "claimNumber"],
        fields: &[
            f("occurredOn", "Data", Date, "{t}.occurred_on"),
            f("occurredTime", "Ora", Text, "{t}.occurred_time"),
            f("personName", "Persona", Text, "{t}.person_name"),
            f("activity", "Attività", Text, "{t}.offer_name"),
            f("place", "Luogo", Text, "{t}.place"),
            f("description", "Descrizione", Text, "{t}.description"),
            f("policy", "Polizza", Text, "{t}.policy_name"),
            codes(
                "claimStatus",
                "Denuncia",
                "{t}.claim_status",
                crate::actions::injuries::CLAIM_STATUSES,
            ),
            f("claimNumber", "Numero pratica", Text, "{t}.claim_number"),
            f("claimedOn", "Denunciato il", Date, "{t}.claimed_on"),
            f("note", "Note", Text, "{t}.note"),
        ],
        navs: &[one(
            "person",
            "Persona collegata",
            "persons",
            "{c}.id = {t}.person_id",
        )],
        ..BASE
    },
];
