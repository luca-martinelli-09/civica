//! Il catalogo delle esportazioni: gli insiemi, i loro campi e i collegamenti, scritti qui e solo
//! qui. Ogni espressione SQL è testo fisso del codice (`{t}` è l'alias della tabella): una
//! richiesta sceglie fra questi nomi, mai scrive SQL. Qui le persone e la struttura; contabilità,
//! documenti, prenotazioni, RASD e registri sono in `sets`.

use serde::Serialize;

use crate::permissions::{LEDGER_MANAGE, PAYMENT_RECORD, PERSON_READ};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = QueryKind)]
pub enum Kind {
    Text,
    Number,
    /// Importo in euro (con i decimali).
    Money,
    Date,
    Bool,
}

pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub sql: &'static str,
    /// I codici ammessi e la loro etichetta, per i campi che hanno un elenco chiuso.
    pub values: &'static [(&'static str, &'static str)],
    /// SQL delle scelte (valore, nome) per i campi che puntano a una riga dell'ente: le mostra il
    /// costruttore. Vuoto, nessuna.
    pub choices: &'static str,
}

pub struct Nav {
    pub name: &'static str,
    pub label: &'static str,
    pub target: &'static str,
    pub many: bool,
    /// Condizione del collegamento: `{t}` la tabella di partenza, `{c}` quella collegata.
    pub on: &'static str,
}

/// I campi che decide l'ente: le loro colonne le legge `dynamic` dal database.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dynamic {
    /// Campi personalizzati delle persone (`custom/<chiave>`).
    Person,
    /// Campi personalizzati dei rapporti (`custom/<chiave>`).
    Relationship,
    /// Campi personalizzati dei soci (`custom/<chiave>`).
    Membership,
    /// Risposte della prenotazione al modulo dello spazio (`answers/<chiave>`).
    Booking,
    /// Risposte di ogni partecipante (`answers/<chiave>`).
    Attendee,
}

pub struct Entity {
    pub name: &'static str,
    pub label: &'static str,
    /// Si può scegliere come insieme di partenza (le altre si raggiungono dai collegamenti).
    pub root: bool,
    /// La tabella; vuota se le righe vengono da `source`.
    pub table: &'static str,
    /// Una sottoquery al posto della tabella, con almeno `tenant_id` e `id`.
    pub source: Option<fn() -> String>,
    /// Righe da tenere quando l'insieme è di partenza o un collegamento uno-a-molti.
    pub keep: &'static str,
    /// Permesso che serve per leggerlo; `OPEN`, basta quello dell'insieme di partenza.
    pub permission: &'static str,
    /// Percorsi in cui cerca `$search`, oltre alle colonne scelte.
    pub search: &'static [&'static str],
    pub dynamic: Option<Dynamic>,
    pub fields: &'static [Field],
    pub navs: &'static [Nav],
}

/// La struttura dell'ente (entità, sezioni, stagioni): solo nomi, si raggiunge dai collegamenti.
pub const OPEN: &str = "";

pub(super) const BASE: Entity = Entity {
    name: "",
    label: "",
    root: false,
    table: "",
    source: None,
    keep: "true",
    permission: PERSON_READ,
    search: &[],
    dynamic: None,
    fields: &[],
    navs: &[],
};

impl Entity {
    /// Ciò che va dopo `from` o `join`.
    pub fn from(&self) -> String {
        match self.source {
            Some(sql) => format!("({})", sql()),
            None => self.table.to_owned(),
        }
    }
}

/// La lingua dell'ente, per i nomi tradotti.
macro_rules! lang {
    () => {
        "(select default_locale from platform.tenant where id = app_tenant())"
    };
}
pub(super) const LANG: &str = lang!();

/// L'identificativo di una riga, con le scelte per il costruttore (vuoto: nessuna).
pub(super) const fn id(choices: &'static str) -> Field {
    Field {
        name: "id",
        label: "Identificativo",
        kind: Text,
        sql: "{t}.id::text",
        values: &[],
        choices,
    }
}

pub(super) const fn f(
    name: &'static str,
    label: &'static str,
    kind: Kind,
    sql: &'static str,
) -> Field {
    Field {
        name,
        label,
        kind,
        sql,
        values: &[],
        choices: "",
    }
}

/// Un campo di testo con un elenco chiuso di codici.
pub(super) const fn codes(
    name: &'static str,
    label: &'static str,
    sql: &'static str,
    values: &'static [(&'static str, &'static str)],
) -> Field {
    Field {
        name,
        label,
        kind: Text,
        sql,
        values,
        choices: "",
    }
}

pub(super) const fn one(
    name: &'static str,
    label: &'static str,
    target: &'static str,
    on: &'static str,
) -> Nav {
    Nav {
        name,
        label,
        target,
        many: false,
        on,
    }
}

pub(super) const fn many(
    name: &'static str,
    label: &'static str,
    target: &'static str,
    on: &'static str,
) -> Nav {
    Nav {
        name,
        label,
        target,
        many: true,
        on,
    }
}

use Kind::{Bool, Date, Money, Number, Text};

/// Il giorno italiano di oggi.
pub const TODAY: &str = "((now() at time zone 'Europe/Rome')::date)";

pub(super) const NAME: &str = concat!(
    "coalesce({t}.name_i18n ->> ",
    lang!(),
    ", {t}.name_i18n ->> 'it', {t}.code)"
);

/// Le scelte di una tabella con `code` e `name_i18n`.
macro_rules! named {
    ($table:literal) => {
        concat!(
            "select id::text, coalesce(name_i18n ->> ",
            lang!(),
            ", name_i18n ->> 'it', code) from ",
            $table,
            " order by 2"
        )
    };
}

const ENTITIES: &[Entity] = &[
    Entity {
        name: "persons",
        label: "Persone",
        root: true,
        table: "person",
        keep: "{t}.deleted_at is null and {t}.merged_into_person_id is null",
        permission: PERSON_READ,
        search: &["lastName", "firstName", "taxCode", "email", "phone", "city"],
        dynamic: Some(Dynamic::Person),
        fields: &[
            f("lastName", "Cognome", Text, "{t}.last_name"),
            f("firstName", "Nome", Text, "{t}.first_name"),
            f("taxCode", "Codice fiscale", Text, "{t}.tax_code"),
            f("birthDate", "Nascita", Date, "{t}.birth_date"),
            f(
                "age",
                "Età",
                Number,
                "extract(year from age(((now() at time zone 'Europe/Rome')::date), {t}.birth_date))::int",
            ),
            f("sex", "Sesso", Text, "{t}.sex"),
            f("birthPlace", "Luogo di nascita", Text, "{t}.birth_place"),
            f("citizenship", "Cittadinanza", Text, "{t}.citizenship"),
            f("email", "Email", Text, "{t}.email"),
            f("phone", "Telefono", Text, "{t}.phone"),
            f("street", "Indirizzo", Text, "{t}.street"),
            f("postalCode", "CAP", Text, "{t}.postal_code"),
            f("city", "Comune", Text, "{t}.city"),
            f("province", "Provincia", Text, "{t}.province"),
            f("country", "Paese", Text, "{t}.country"),
            f(
                "residence",
                "Residenza",
                Text,
                "nullif(concat_ws(' ', {t}.street, {t}.postal_code, {t}.city, {t}.province), '')",
            ),
            f(
                "inTrash",
                "Nel cestino",
                Bool,
                "({t}.deleted_at is not null)",
            ),
            f(
                "archived",
                "Archiviata",
                Bool,
                "({t}.archived_at is not null)",
            ),
            f(
                "dataReviewOpen",
                "Revisione dei dati da confermare",
                Bool,
                "(exists (select 1 from data_review_request h where h.person_id = {t}.id and h.completed_at is null))",
            ),
            f(
                "tags",
                "Tag",
                Text,
                "(select string_agg(x, ', ' order by lower(x)) from jsonb_array_elements_text({t}.tags) x)",
            ),
            f("deceasedOn", "Deceduta il", Date, "{t}.deceased_on"),
            f(
                "createdOn",
                "Inserita il",
                Date,
                "(({t}.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
        ],
        navs: &[
            many(
                "memberships",
                "Soci",
                "memberships",
                "{c}.person_id = {t}.id",
            ),
            many("cards", "Tessere", "cards", "{c}.person_id = {t}.id"),
            many("consents", "Consensi", "consents", "{c}.person_id = {t}.id"),
            many(
                "enrollments",
                "Iscrizioni",
                "enrollments",
                "{c}.person_id = {t}.id",
            ),
            many(
                "installments",
                "Rate",
                "installments",
                "{c}.person_id = {t}.id",
            ),
            many(
                "payments",
                "Incassi",
                "payments",
                "{c}.payer_person_id = {t}.id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "memberships",
        label: "Soci",
        root: true,
        table: "membership",
        keep: "true",
        permission: PERSON_READ,
        search: &["holderLastName", "person/firstName", "holderFiscalId"],
        fields: &[
            f("number", "Numero socio", Number, "{t}.member_number"),
            f("category", "Categoria", Text, "{t}.category"),
            f("admittedOn", "Ammesso il", Date, "{t}.admitted_on"),
            f(
                "admittedYear",
                "Anno di ammissione",
                Number,
                "coalesce({t}.admitted_year::int, extract(year from {t}.admitted_on)::int)",
            ),
            f(
                "memberSinceYear",
                "Socio dal",
                Number,
                "{t}.member_since_year",
            ),
            f("status", "Stato", Text, "{t}.status_code"),
            f("active", "Attivo", Bool, "({t}.ended_on is null)"),
            f("endedOn", "Cessato il", Date, "{t}.ended_on"),
            f(
                "endReason",
                "Causa della cessazione",
                Text,
                "{t}.end_reason",
            ),
            f("admissionRef", "Delibera", Text, "{t}.admission_ref"),
            f(
                "coveredUntil",
                "Coperto fino al",
                Date,
                "(select max(x.ends_on) from membership_period x where x.membership_id = {t}.id)",
            ),
            // come la scheda del socio (`MEMBER_SELECT`): la regola del tipo prima di quella generale
            f(
                "canVote",
                "Ha diritto di voto",
                Bool,
                "coalesce((select r.can_vote from membership_status_rule r where r.legal_entity_id = {t}.legal_entity_id and r.code = {t}.status_code and (r.membership_type_id is null or r.membership_type_id = {t}.membership_type_id) order by r.membership_type_id is null limit 1), false)",
            ),
            // la data, o il solo anno per i soci di cui non si sa il giorno
            f(
                "admission",
                "Ammissione (data o anno)",
                Text,
                "coalesce(to_char({t}.admitted_on, 'DD/MM/YYYY'), {t}.admitted_year::text)",
            ),
            codes(
                "holderKind",
                "Persona o ente",
                "case when {t}.organization_id is null then 'person' else 'organization' end",
                &[("person", "Persona"), ("organization", "Ente")],
            ),
            f(
                "holderLastName",
                "Cognome o ente",
                Text,
                "coalesce((select h.last_name from person h where h.id = {t}.person_id), (select h.name from organization h where h.id = {t}.organization_id))",
            ),
            f(
                "holderTaxCode",
                "Codice fiscale di persona o ente",
                Text,
                "coalesce((select h.tax_code from person h where h.id = {t}.person_id), (select h.tax_code from organization h where h.id = {t}.organization_id))",
            ),
            f(
                "holderFiscalId",
                "Codice fiscale o partita IVA",
                Text,
                "coalesce((select h.tax_code from person h where h.id = {t}.person_id), (select coalesce(h.tax_code, h.vat_number) from organization h where h.id = {t}.organization_id))",
            ),
            f(
                "holderEmail",
                "Email di persona o ente",
                Text,
                "coalesce((select h.email from person h where h.id = {t}.person_id), (select h.email from organization h where h.id = {t}.organization_id))",
            ),
            f(
                "representative",
                "Rappresentante dell'ente",
                Text,
                "(select nullif(concat_ws(' ', h.first_name, h.last_name), '') from person h where h.id = {t}.representative_person_id)",
            ),
            f(
                "inTrash",
                "Nel cestino",
                Bool,
                "(exists (select 1 from person h where h.id = {t}.person_id and h.deleted_at is not null) or exists (select 1 from organization h where h.id = {t}.organization_id and h.deleted_at is not null))",
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one(
                "organization",
                "Organizzazione",
                "organizations",
                "{c}.id = {t}.organization_id",
            ),
            one(
                "legalEntity",
                "Ente",
                "legalEntities",
                "{c}.id = {t}.legal_entity_id",
            ),
            one(
                "type",
                "Tipo di tessera",
                "membershipTypes",
                "{c}.id = {t}.membership_type_id",
            ),
            many(
                "periods",
                "Periodi coperti",
                "membershipPeriods",
                "{c}.membership_id = {t}.id",
            ),
        ],
        dynamic: Some(Dynamic::Membership),
        ..BASE
    },
    Entity {
        name: "membershipPeriods",
        label: "Periodi coperti dei soci",
        root: true,
        table: "membership_period",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("startsOn", "Dal", Date, "{t}.starts_on"),
            f("endsOn", "Al", Date, "{t}.ends_on"),
            codes(
                "source",
                "Origine",
                "{t}.source",
                &[
                    ("payment", "Pagamento"),
                    ("manual", "A mano"),
                    ("import", "Import"),
                ],
            ),
            f(
                "hasCharge",
                "Ha l'addebito della quota",
                Bool,
                "({t}.charge_id is not null)",
            ),
            f(
                "inEnrollment",
                "Quota compresa in un corso",
                Bool,
                "({t}.enrollment_id is not null)",
            ),
            // come `PaidPeriod::with_status`: esente, pagata per intero o compresa in un corso, da pagare
            codes(
                "feeStatus",
                "Quota",
                "case when {t}.exempt_reason is not null then 'exempt' when {t}.enrollment_id is not null then 'paid' when {t}.charge_id is not null and coalesce((select sum(pa.amount_cents) from installment i join payment_allocation pa on pa.installment_id = i.id join payment p on p.id = pa.payment_id where i.charge_id = {t}.charge_id and p.status not in ('failed', 'cancelled')), 0) >= (select c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a where a.charge_id = c.id), 0) from charge c where c.id = {t}.charge_id) then 'paid' else 'due' end",
                &[
                    ("paid", "Pagata"),
                    ("due", "Da pagare"),
                    ("exempt", "Esente"),
                ],
            ),
            f(
                "exemptReason",
                "Motivo dell'esenzione",
                Text,
                "{t}.exempt_reason",
            ),
            f(
                "exemptRef",
                "Delibera dell'esenzione",
                Text,
                "{t}.exempt_ref",
            ),
        ],
        navs: &[
            one(
                "membership",
                "Socio",
                "memberships",
                "{c}.id = {t}.membership_id",
            ),
            one("charge", "Addebito", "charges", "{c}.id = {t}.charge_id"),
            one(
                "enrollment",
                "Iscrizione",
                "enrollments",
                "{c}.id = {t}.enrollment_id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "cards",
        label: "Tessere",
        root: true,
        table: "card",
        keep: "true",
        permission: PERSON_READ,
        search: &["person/lastName", "person/firstName", "person/taxCode"],
        fields: &[
            f("number", "Numero tessera", Text, "{t}.card_number"),
            f("type", "Tipo", Text, "{t}.card_type"),
            f("validFrom", "Valida dal", Date, "{t}.valid_from"),
            f("validTo", "Valida al", Date, "{t}.valid_to"),
            f(
                "valid",
                "Valida oggi",
                Bool,
                "(coalesce({t}.valid_from <= ((now() at time zone 'Europe/Rome')::date), true) and coalesce({t}.valid_to >= ((now() at time zone 'Europe/Rome')::date), true))",
            ),
            f("insurance", "Assicurazione", Text, "{t}.insurance"),
            f(
                "rasdNotifiedOn",
                "Comunicata al RASD il",
                Date,
                "{t}.rasd_notified_on",
            ),
            f(
                "rasdNotified",
                "Comunicata al RASD",
                Bool,
                "({t}.rasd_notified_on is not null)",
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one(
                "affiliationBody",
                "Ente di affiliazione",
                "affiliationBodies",
                "{c}.id = {t}.affiliation_body_id",
            ),
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
            one("season", "Stagione", "seasons", "{c}.id = {t}.season_id"),
            // senza una stagione sua, quelle in cui la tessera vale almeno un giorno
            many(
                "seasonsCovered",
                "Stagioni coperte",
                "seasons",
                "({c}.id = {t}.season_id or ({t}.season_id is null and {t}.valid_from <= {c}.ends_on and {t}.valid_to >= {c}.starts_on))",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "enrollments",
        label: "Iscrizioni",
        root: true,
        table: "enrollment",
        keep: "true",
        permission: PERSON_READ,
        search: &["person/lastName", "person/firstName", "person/taxCode"],
        fields: &[
            codes(
                "status",
                "Stato",
                "{t}.status",
                &[
                    ("pending_payment", "Da pagare"),
                    ("pending_approval", "Da approvare"),
                    ("pending_signature", "Manca una firma"),
                    ("waitlisted", "In lista d'attesa"),
                    ("place_offered", "Posto offerto"),
                    ("active", "Iscritto"),
                    ("trial", "In prova"),
                    ("suspended", "Sospeso"),
                    ("withdrawn", "Ritirato"),
                    ("transferred", "Trasferito"),
                    ("rejected", "Respinto"),
                    ("completed", "Concluso"),
                ],
            ),
            // come `Enrollment::ATTENDING`: chi frequenta, e l'assicurazione copre
            f(
                "attending",
                "Ha il posto",
                Bool,
                "({t}.status in ('active', 'trial', 'suspended'))",
            ),
            codes(
                "channel",
                "Canale",
                "{t}.channel",
                &[
                    ("online", "Online"),
                    ("desk", "In segreteria"),
                    ("import", "Importata"),
                ],
            ),
            f(
                "participantCategory",
                "Categoria",
                Text,
                "{t}.participant_category",
            ),
            f(
                "enrolledOn",
                "Iscritto il",
                Date,
                "(({t}.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
            f(
                "activatedOn",
                "Attiva dal",
                Date,
                "(({t}.activated_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
            f(
                "withdrawnOn",
                "Ritirato il",
                Date,
                "(({t}.withdrawn_at at time zone 'UTC') at time zone 'Europe/Rome')::date",
            ),
            f("endedOn", "Terminata il", Date, "{t}.ended_on"),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one("offer", "Attività", "offers", "{c}.id = {t}.offer_id"),
            many(
                "installments",
                "Rate",
                "installments",
                "{c}.charge_id in (select ch.id from charge ch where ch.tenant_id = {t}.tenant_id and ch.enrollment_id = {t}.id)",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "installments",
        label: "Rate",
        root: true,
        table: "installment_status",
        // le rate annullate da ritiri e modifiche non contano
        keep: "not exists (select 1 from installment i where i.tenant_id = {t}.tenant_id and i.id = {t}.id and i.cancelled_at is not null)",
        permission: PAYMENT_RECORD,
        fields: &[
            f("number", "Rata", Number, "{t}.seq"),
            f("dueDate", "Scadenza", Date, "{t}.due_date"),
            f("amount", "Importo", Money, "({t}.amount_cents / 100.0)"),
            f("paid", "Pagato", Money, "({t}.paid_cents / 100.0)"),
            f("open", "Da pagare", Money, "({t}.open_cents / 100.0)"),
            codes(
                "status",
                "Stato",
                "{t}.status",
                &[
                    ("open", "Da pagare"),
                    ("overdue", "Scaduto"),
                    ("paid", "Pagato"),
                ],
            ),
        ],
        navs: &[
            one("person", "Persona", "persons", "{c}.id = {t}.person_id"),
            one("charge", "Addebito", "charges", "{c}.id = {t}.charge_id"),
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
        ],
        ..BASE
    },
    Entity {
        name: "payments",
        label: "Incassi",
        root: true,
        table: "payment",
        keep: "{t}.voided_at is null",
        permission: PAYMENT_RECORD,
        fields: &[
            f("receivedOn", "Data", Date, "{t}.received_on"),
            f("amount", "Importo", Money, "({t}.amount_cents / 100.0)"),
            f("fee", "Commissioni", Money, "({t}.fee_cents / 100.0)"),
            codes(
                "method",
                "Metodo",
                "{t}.method",
                &[
                    ("card", "Carta online"),
                    ("paypal", "PayPal"),
                    ("sepa_debit", "Addebito SEPA"),
                    ("bank_transfer", "Bonifico"),
                    ("cash", "Contanti"),
                    ("pos", "POS"),
                    ("check", "Assegno"),
                    ("voucher", "Voucher o quota di terzi"),
                    ("credit", "Credito"),
                    ("other", "Altro"),
                ],
            ),
            codes(
                "status",
                "Stato",
                "{t}.status",
                &[
                    ("pending", "In attesa"),
                    ("succeeded", "Riuscito"),
                    ("failed", "Fallito"),
                    ("cancelled", "Annullato"),
                ],
            ),
            f("provider", "Provider", Text, "{t}.provider"),
            f("note", "Nota", Text, "{t}.note"),
        ],
        navs: &[
            one(
                "payer",
                "Pagante",
                "persons",
                "{c}.id = {t}.payer_person_id",
            ),
            one(
                "payerOrganization",
                "Organizzazione pagante",
                "organizations",
                "{c}.id = {t}.payer_organization_id",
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
    // da qui gli insiemi che si raggiungono solo dai collegamenti
    Entity {
        name: "charges",
        label: "Addebiti",
        root: false,
        table: "charge",
        keep: "{t}.cancelled_at is null",
        permission: PAYMENT_RECORD,
        fields: &[
            f("description", "Descrizione", Text, "{t}.description"),
            f("fiscalYear", "Esercizio", Number, "{t}.fiscal_year"),
            f(
                "listAmount",
                "Importo di listino",
                Money,
                "({t}.list_amount_cents / 100.0)",
            ),
            f("source", "Origine", Text, "{t}.source"),
            f(
                "paid",
                "Incassato",
                Money,
                "(coalesce((select sum(pa.amount_cents) from installment i join payment_allocation pa on pa.installment_id = i.id join payment p on p.id = pa.payment_id where i.charge_id = {t}.id and p.status = 'succeeded'), 0) / 100.0)",
            ),
            f(
                "paymentId",
                "Ultimo incasso",
                Text,
                "(select p.id::text from installment i join payment_allocation pa on pa.installment_id = i.id join payment p on p.id = pa.payment_id where i.charge_id = {t}.id and p.status = 'succeeded' order by p.received_on desc, p.id limit 1)",
            ),
        ],
        navs: &[
            one(
                "enrollment",
                "Iscrizione",
                "enrollments",
                "{c}.id = {t}.enrollment_id",
            ),
            one("season", "Stagione", "seasons", "{c}.id = {t}.season_id"),
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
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
        name: "offers",
        label: "Attività",
        root: true,
        table: "offer",
        keep: "{t}.deleted_at is null and (coalesce(current_setting('app.offers', true), '') = '' or {t}.id = any(nullif(current_setting('app.offers', true), '')::uuid[]))",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
            f("startsOn", "Inizio", Date, "{t}.starts_on"),
            f("endsOn", "Fine", Date, "{t}.ends_on"),
            f("status", "Stato", Text, "{t}.status"),
            f(
                "periodFrom",
                "Dal (anche della stagione)",
                Date,
                "coalesce({t}.starts_on, (select h.starts_on from season h where h.id = {t}.season_id))",
            ),
            f(
                "periodTo",
                "Al (anche della stagione)",
                Date,
                "coalesce({t}.ends_on, (select h.ends_on from season h where h.id = {t}.season_id))",
            ),
            // chi ha avuto il posto, anche se poi si è ritirato
            f(
                "participants",
                "Partecipanti",
                Number,
                "(select count(distinct h.person_id) from enrollment h where h.offer_id = {t}.id and h.activated_at is not null)",
            ),
            f(
                "rasd",
                "Attività del RASD",
                Bool,
                "({t}.rasd_activity is not null)",
            ),
            f(
                "rasdBody",
                "Organismo",
                Text,
                "({t}.rasd_activity ->> 'body')",
            ),
            codes(
                "rasdKind",
                "Tipo di attività",
                "({t}.rasd_activity ->> 'kind')",
                crate::actions::rasd::ACTIVITY_KINDS,
            ),
            codes(
                "rasdLevel",
                "Livello",
                "({t}.rasd_activity ->> 'level')",
                crate::actions::rasd::LEVELS,
            ),
            f(
                "rasdDisciplines",
                "Discipline",
                Text,
                "({t}.rasd_activity ->> 'disciplines')",
            ),
            f(
                "rasdPlace",
                "Luogo",
                Text,
                "({t}.rasd_activity ->> 'place')",
            ),
            f(
                "rasdNotifiedOn",
                "Comunicata al RASD il",
                Date,
                "{t}.rasd_notified_on",
            ),
            f(
                "rasdNotified",
                "Comunicata al RASD",
                Bool,
                "({t}.rasd_notified_on is not null)",
            ),
        ],
        navs: &[
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
            one("season", "Stagione", "seasons", "{c}.id = {t}.season_id"),
            // senza una stagione sua, quelle che le sue date toccano
            many(
                "seasonsCovered",
                "Stagioni coperte",
                "seasons",
                "({c}.id = {t}.season_id or ({t}.season_id is null and coalesce({t}.starts_on, {c}.starts_on) <= {c}.ends_on and coalesce({t}.ends_on, {c}.ends_on) >= {c}.starts_on))",
            ),
            many(
                "enrollments",
                "Iscrizioni",
                "enrollments",
                "{c}.offer_id = {t}.id",
            ),
        ],
        ..BASE
    },
    Entity {
        name: "sections",
        label: "Sezioni",
        root: false,
        table: "section",
        keep: "true",
        permission: OPEN,
        fields: &[
            id(named!("section")),
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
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
        name: "seasons",
        label: "Stagioni",
        root: false,
        table: "season",
        keep: "true",
        permission: OPEN,
        fields: &[
            id("select id::text, code from season order by starts_on desc"),
            f("code", "Codice", Text, "{t}.code"),
            f("startsOn", "Inizio", Date, "{t}.starts_on"),
            f("endsOn", "Fine", Date, "{t}.ends_on"),
        ],
        navs: &[],
        ..BASE
    },
    Entity {
        name: "legalEntities",
        label: "Enti",
        root: false,
        table: "legal_entity",
        keep: "true",
        permission: OPEN,
        fields: &[
            id("select id::text, name from legal_entity order by name"),
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, "{t}.name"),
            f("taxCode", "Codice fiscale", Text, "{t}.tax_code"),
        ],
        navs: &[],
        ..BASE
    },
    Entity {
        name: "affiliationBodies",
        label: "Enti di affiliazione",
        root: false,
        table: "affiliation_body",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            id("select id::text, name from affiliation_body order by name"),
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, "{t}.name"),
            f("kind", "Tipo", Text, "{t}.kind"),
        ],
        navs: &[],
        ..BASE
    },
    Entity {
        name: "membershipTypes",
        label: "Tipi di tessera",
        root: false,
        table: "membership_type",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
        ],
        navs: &[],
        ..BASE
    },
    Entity {
        name: "organizations",
        label: "Organizzazioni",
        root: false,
        table: "organization",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("name", "Nome", Text, "{t}.name"),
            f("taxCode", "Codice fiscale", Text, "{t}.tax_code"),
            f("vatNumber", "Partita IVA", Text, "{t}.vat_number"),
            f("email", "Email", Text, "{t}.email"),
        ],
        navs: &[],
        ..BASE
    },
    Entity {
        name: "spaces",
        label: "Spazi",
        table: "space",
        permission: PAYMENT_RECORD,
        fields: &[
            id(named!("space")),
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
        ],
        navs: &[one(
            "section",
            "Sezione",
            "sections",
            "{c}.id = {t}.section_id",
        )],
        ..BASE
    },
    Entity {
        name: "cashAccounts",
        label: "Conti",
        table: "cash_account",
        permission: LEDGER_MANAGE,
        fields: &[
            id("select id::text, name from cash_account order by name"),
            f("name", "Nome", Text, "{t}.name"),
        ],
        ..BASE
    },
    Entity {
        name: "tags",
        label: "Tag",
        table: "tag",
        permission: LEDGER_MANAGE,
        fields: &[
            id("select id::text, name from tag order by lower(name)"),
            f("name", "Nome", Text, "{t}.name"),
            f("reportLine", "Voce del modello D", Text, "{t}.report_line"),
        ],
        ..BASE
    },
    Entity {
        name: "costCenters",
        label: "Centri di costo",
        table: "cost_center",
        permission: LEDGER_MANAGE,
        fields: &[
            id("select id::text, name from cost_center order by name"),
            f("name", "Nome", Text, "{t}.name"),
        ],
        ..BASE
    },
    Entity {
        name: "revenueCategories",
        label: "Voci d'entrata",
        table: "revenue_category",
        permission: LEDGER_MANAGE,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
        ],
        ..BASE
    },
    Entity {
        name: "relationshipTypes",
        label: "Tipi di rapporto",
        table: "relationship_type",
        fields: &[
            id(named!("relationship_type")),
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME),
        ],
        ..BASE
    },
];

/// Tutti gli insiemi: prima quelli di persone e struttura, poi quelli di `sets`.
pub fn entities() -> impl Iterator<Item = &'static Entity> {
    ENTITIES.iter().chain(super::sets::ENTITIES)
}

pub fn entity(name: &str) -> Option<&'static Entity> {
    entities().find(|e| e.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collegamenti_verso_insiemi_che_esistono() {
        for e in entities() {
            assert_ne!(e.table.is_empty(), e.source.is_none(), "{}", e.name);
            for n in e.navs {
                assert!(entity(n.target).is_some(), "{}.{}", e.name, n.name);
                assert!(
                    e.fields.iter().all(|f| f.name != n.name),
                    "{}.{}",
                    e.name,
                    n.name
                );
            }
        }
    }
}
