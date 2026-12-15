//! Il catalogo delle esportazioni: gli insiemi, i loro campi e i collegamenti, scritti qui e solo
//! qui. Ogni espressione SQL è testo fisso del codice (`{t}` è l'alias della tabella): una
//! richiesta sceglie fra questi nomi, mai scrive SQL.

use serde::Serialize;

use crate::permissions::{PAYMENT_RECORD, PERSON_READ};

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
}

pub struct Nav {
    pub name: &'static str,
    pub label: &'static str,
    pub target: &'static str,
    pub many: bool,
    /// Condizione del collegamento: `{t}` la tabella di partenza, `{c}` quella collegata.
    pub on: &'static str,
}

pub struct Entity {
    pub name: &'static str,
    pub label: &'static str,
    /// Si può scegliere come insieme di partenza (le altre si raggiungono dai collegamenti).
    pub root: bool,
    pub table: &'static str,
    /// Righe da tenere quando l'insieme è di partenza o un collegamento uno-a-molti.
    pub keep: &'static str,
    pub permission: &'static str,
    pub fields: &'static [Field],
    pub navs: &'static [Nav],
}

const fn f(name: &'static str, label: &'static str, kind: Kind, sql: &'static str) -> Field {
    Field {
        name,
        label,
        kind,
        sql,
        values: &[],
    }
}

/// Un campo di testo con un elenco chiuso di codici.
const fn codes(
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
    }
}

const fn one(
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

const fn many(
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

const NAME_IT: &str = "coalesce({t}.name_i18n ->> 'it', {t}.code)";

pub const ENTITIES: &[Entity] = &[
    Entity {
        name: "persons",
        label: "Persone",
        root: true,
        table: "person",
        keep: "{t}.deleted_at is null and {t}.merged_into_person_id is null",
        permission: PERSON_READ,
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
                "archived",
                "Archiviata",
                Bool,
                "({t}.archived_at is not null)",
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
    },
    Entity {
        name: "memberships",
        label: "Soci",
        root: true,
        table: "membership",
        keep: "true",
        permission: PERSON_READ,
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
        ],
    },
    Entity {
        name: "cards",
        label: "Tessere",
        root: true,
        table: "card",
        keep: "true",
        permission: PERSON_READ,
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
        ],
    },
    Entity {
        name: "enrollments",
        label: "Iscrizioni",
        root: true,
        table: "enrollment",
        keep: "true",
        permission: PERSON_READ,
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
                ],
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
    },
    Entity {
        name: "offers",
        label: "Attività",
        root: false,
        table: "offer",
        keep: "{t}.deleted_at is null",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME_IT),
            f("startsOn", "Inizio", Date, "{t}.starts_on"),
            f("endsOn", "Fine", Date, "{t}.ends_on"),
            f("status", "Stato", Text, "{t}.status"),
        ],
        navs: &[
            one("section", "Sezione", "sections", "{c}.id = {t}.section_id"),
            one("season", "Stagione", "seasons", "{c}.id = {t}.season_id"),
        ],
    },
    Entity {
        name: "sections",
        label: "Sezioni",
        root: false,
        table: "section",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, NAME_IT),
        ],
        navs: &[one(
            "legalEntity",
            "Ente",
            "legalEntities",
            "{c}.id = {t}.legal_entity_id",
        )],
    },
    Entity {
        name: "seasons",
        label: "Stagioni",
        root: false,
        table: "season",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("startsOn", "Inizio", Date, "{t}.starts_on"),
            f("endsOn", "Fine", Date, "{t}.ends_on"),
        ],
        navs: &[],
    },
    Entity {
        name: "legalEntities",
        label: "Enti",
        root: false,
        table: "legal_entity",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, "{t}.name"),
            f("taxCode", "Codice fiscale", Text, "{t}.tax_code"),
        ],
        navs: &[],
    },
    Entity {
        name: "affiliationBodies",
        label: "Enti di affiliazione",
        root: false,
        table: "affiliation_body",
        keep: "true",
        permission: PERSON_READ,
        fields: &[
            f("code", "Codice", Text, "{t}.code"),
            f("name", "Nome", Text, "{t}.name"),
            f("kind", "Tipo", Text, "{t}.kind"),
        ],
        navs: &[],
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
            f("name", "Nome", Text, NAME_IT),
        ],
        navs: &[],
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
            f("email", "Email", Text, "{t}.email"),
        ],
        navs: &[],
    },
];

pub fn entity(name: &str) -> Option<&'static Entity> {
    ENTITIES.iter().find(|e| e.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collegamenti_verso_insiemi_che_esistono() {
        for e in ENTITIES {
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
