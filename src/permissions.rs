//! Permessi `<risorsa>.<azione>` (analisi D2) dai ruoli assegnati all'account. Il ruolo di sistema
//! `admin` li ha tutti. Un ruolo limitato (a una sezione, a un gruppo, alle persone che segue) dà i suoi
//! permessi sulle sole persone visibili: lo fanno rispettare le policy `reach` (migrazione 0011).

use crate::sql::Fetch as _;
use laravel::db::{self, col};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;

pub const ACCOUNT_INVITE: &str = "account.invite";
pub const PERSON_READ: &str = "person.read";
pub const PERSON_WRITE: &str = "person.write";
pub const PERSON_MERGE: &str = "person.merge";
pub const PERSON_SET_DECEASED: &str = "person.set_deceased";
pub const DOMAIN_MANAGE: &str = "domain.manage";
pub const STRUCTURE_MANAGE: &str = "structure.manage";
pub const ROLE_MANAGE: &str = "role.manage";
pub const TRASH_RESTORE: &str = "trash.restore";
pub const HEALTH_DATA_READ: &str = "health_data.read";
/// Modalità codice HTML dei modelli di documento (§5.14).
pub const TEMPLATE_CODE: &str = "template.code";
/// Testi dei modelli dall'editor visivo, senza codice.
pub const TEMPLATE_EDIT: &str = "template.edit";
/// Esportare e importare la configurazione in YAML (§17.9); l'import vuole anche la verifica in due passaggi.
pub const CONFIG_EXPORT: &str = "config.export";
/// Ammettere soci e registrare le quote; fissare a mano lo stato di un socio.
pub const MEMBERSHIP_ADMIT: &str = "membership.admit";
pub const MEMBERSHIP_STATUS_SET: &str = "membership.status_set";
/// Vedere le attività con iscritti, insegnanti e lezioni, senza recapiti né pagamenti. In un ruolo che
/// arriva solo a chi segue, le sole attività in cui insegna, coi suoi allievi.
pub const OFFER_READ: &str = "offer.read";
/// Creare e modificare offerte; iscrivere, ritirare e approvare le iscrizioni.
pub const OFFER_MANAGE: &str = "offer.manage";
pub const ENROLLMENT_WRITE: &str = "enrollment.write";
pub const CONFIG_IMPORT: &str = "config.import";
/// Registrare incassi e ripartirli sulle rate.
pub const PAYMENT_RECORD: &str = "payment.record";
/// Rimborsare un incasso o metterlo a credito.
pub const REFUND_APPROVE: &str = "refund.approve";
/// Pagare con il credito di una persona.
pub const CREDIT_USE: &str = "credit.use";
/// Annullare un incasso registrato per errore.
pub const PAYMENT_VOID: &str = "payment.void";
/// Scrivere formule di prezzo (espressioni valutate dal server).
pub const RATE_FORMULA: &str = "rate.formula";
/// Registrare qualsiasi occorrenza; l'insegnante registra le sue anche senza.
pub const OCCURRENCE_RECORD: &str = "occurrence.record";
/// Assegnare un'iscrizione a insegnante e orario fisso, o spostarla; con un ruolo su tutto l'ente,
/// anche insegnanti e calendari dei corsi.
pub const ASSIGNMENT_WRITE: &str = "assignment.write";
/// Concedere un recupero fuori dalla regola del registro.
pub const RECOVERY_GRANT: &str = "recovery.grant";
/// Vendere e annullare biglietti allo sportello.
pub const TICKET_SELL: &str = "ticket.sell";
/// Beni, categorie, manutenzioni e inventari.
pub const INVENTORY_MANAGE: &str = "inventory.manage";
/// Consegne, restituzioni e cauzioni dei beni.
pub const LOAN_MANAGE: &str = "loan.manage";
/// Organi e cariche.
pub const GOVERNANCE_MANAGE: &str = "governance.manage";
/// Incarichi dello staff, lettere e compensi.
pub const STAFF_MANAGE: &str = "staff.manage";
/// Verifica degli IBAN dei collaboratori e distinte dei bonifici (il tesoriere).
pub const PAYOUT_MANAGE: &str = "payout.manage";
/// Responsabile della protezione e codice di condotta, con l'elenco di chi non l'ha accettato.
/// Le segnalazioni no: le legge solo il responsabile in carica.
pub const SAFEGUARDING_MANAGE: &str = "safeguarding.manage";
/// Conti, saldi, spese, giroconti, tag, centri di costo e prima nota (il tesoriere).
pub const LEDGER_MANAGE: &str = "ledger.manage";
/// Pratiche: servizi a terzi, sponsor, patrocini, contributi pubblici.
pub const PRACTICE_MANAGE: &str = "practice.manage";
/// Modelli di esportazione, file generati e invii programmati (contengono dati personali).
pub const EXPORT_MANAGE: &str = "export.manage";
/// Vedere progetti e cose da fare dell'ente (non si limita per sezione o gruppo).
pub const PROJECT_READ: &str = "project.read";
/// Creare e modificare progetti, cose da fare e fasi.
pub const PROJECT_MANAGE: &str = "project.manage";
/// Webhook verso sistemi esterni (luci, porte, gestionali) e il loro registro.
pub const WEBHOOK_MANAGE: &str = "webhook.manage";
/// Chiavi dell'API pubblica per le integrazioni esterne.
pub const API_KEY_MANAGE: &str = "api_key.manage";
/// Esportazione completa dei dati dell'ente (GDPR, portabilità).
pub const DATA_EXPORT: &str = "data.export";
/// Import guidato da Excel di soci, rate e consegne, e il suo annullamento.
pub const DATA_IMPORT: &str = "data.import";
/// Anonimizzare una persona (diritto alla cancellazione): irreversibile.
pub const PERSON_ERASE: &str = "person.erase";
/// Scrivere regole d'iscrizione in forma di espressione.
pub const RULE_SCRIPT: &str = "rule.script";
/// Il registro delle email inviate: leggerle, ritentarle, annullarle e rinviarle.
pub const EMAIL_LOG_MANAGE: &str = "email_log.manage";
/// Inviare avvisi per email a tutti, a una sezione, a un'attività o a un gruppo.
pub const COMMUNICATION_SEND: &str = "communication.send";
/// Registro infortuni (dati sanitari) e denunce all'assicurazione.
pub const INJURY_MANAGE: &str = "injury.manage";

/// Permessi che un ruolo dell'ente può avere; le etichette stanno nel frontend (`perm_<codice>`).
pub const CATALOG: &[&str] = &[
    PERSON_READ,
    PERSON_WRITE,
    PERSON_MERGE,
    PERSON_SET_DECEASED,
    ACCOUNT_INVITE,
    ROLE_MANAGE,
    TRASH_RESTORE,
    HEALTH_DATA_READ,
    STRUCTURE_MANAGE,
    DOMAIN_MANAGE,
    TEMPLATE_CODE,
    TEMPLATE_EDIT,
    CONFIG_EXPORT,
    CONFIG_IMPORT,
    MEMBERSHIP_ADMIT,
    MEMBERSHIP_STATUS_SET,
    OFFER_READ,
    OFFER_MANAGE,
    ENROLLMENT_WRITE,
    PAYMENT_RECORD,
    REFUND_APPROVE,
    CREDIT_USE,
    PAYMENT_VOID,
    RATE_FORMULA,
    OCCURRENCE_RECORD,
    ASSIGNMENT_WRITE,
    RECOVERY_GRANT,
    TICKET_SELL,
    INVENTORY_MANAGE,
    LOAN_MANAGE,
    GOVERNANCE_MANAGE,
    STAFF_MANAGE,
    PAYOUT_MANAGE,
    SAFEGUARDING_MANAGE,
    INJURY_MANAGE,
    COMMUNICATION_SEND,
    LEDGER_MANAGE,
    PRACTICE_MANAGE,
    PROJECT_READ,
    PROJECT_MANAGE,
    EXPORT_MANAGE,
    WEBHOOK_MANAGE,
    EMAIL_LOG_MANAGE,
    API_KEY_MANAGE,
    DATA_EXPORT,
    DATA_IMPORT,
    PERSON_ERASE,
    RULE_SCRIPT,
];

/// Permessi che riguardano le persone e i loro dati: i soli che si danno a un ruolo limitato, perché
/// il limite filtra le persone e non il resto (contabilità, impostazioni, inventario).
pub const LIMITED: &[&str] = &[
    PERSON_READ,
    PERSON_WRITE,
    HEALTH_DATA_READ,
    OFFER_READ,
    ENROLLMENT_WRITE,
    PAYMENT_RECORD,
    CREDIT_USE,
    OCCURRENCE_RECORD,
    ASSIGNMENT_WRITE,
    RECOVERY_GRANT,
    LOAN_MANAGE,
    INJURY_MANAGE,
];

pub async fn has(account_id: Uuid, permission: &str) -> laravel::Result<bool> {
    Ok(!held(account_id, &[permission]).await?.is_empty())
}

/// Ha il permesso su questa persona: come `has`, ma conta solo la portata dei ruoli che lo danno.
/// Per ciò che si mostra o si nasconde senza rifiutare la richiesta.
pub async fn has_over(account_id: Uuid, permission: &str, person: Uuid) -> laravel::Result<bool> {
    if !has(account_id, permission).await? {
        return Ok(false);
    }
    if everywhere(account_id, permission).await? {
        return Ok(true);
    }
    // SQL: la funzione della portata per un permesso
    crate::sql::query("select coalesce($1 = any(app_reach_for(array[$2])::uuid[]), true)")
        .bind(person)
        .bind(permission.to_owned())
        .scalar_one()
        .await
}

/// Quali di questi permessi ha oggi l'account, con una query sola.
pub async fn held(account_id: Uuid, permissions: &[&str]) -> laravel::Result<Vec<String>> {
    // dati sanitari e tutela non vanno a un assistente esterno, qualunque ruolo abbia l'account
    let external = crate::mcp::current().is_some();
    let asked: Vec<String> = permissions
        .iter()
        .filter(|p| {
            !(external && [HEALTH_DATA_READ, SAFEGUARDING_MANAGE, INJURY_MANAGE].contains(p))
        })
        .map(|p| (*p).to_owned())
        .collect();
    if asked.is_empty() || crate::tenancy::portal_only() {
        return Ok(vec![]);
    }
    // SQL: ruoli di oggi col permesso in un join a sinistra, o il ruolo admin di sistema
    crate::sql::query(
        "select p.code from unnest($2::text[]) as p(code)
         where exists (
             select 1
             from role_assignment ra
             join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             left join role_permission rp on rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = p.code
             where ra.account_id = $1
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
               and ((r.is_system and r.key = 'admin') or rp.permission is not null))",
    )
    .bind(account_id)
    .bind(asked)
    .scalar_all()
    .await
}

/// Uno di questi permessi viene da un ruolo che non si ferma a chi l'account segue (`own`): le
/// lezioni e le attività non hanno una persona che le policy `reach` possano nascondere.
pub async fn beyond_own(account_id: Uuid, permissions: &[&str]) -> laravel::Result<bool> {
    with_reach(account_id, permissions, &["all", "section", "group"]).await
}

/// Il permesso viene da un ruolo su tutto l'ente.
pub async fn everywhere(account_id: Uuid, permission: &str) -> laravel::Result<bool> {
    with_reach(account_id, &[permission], &["all"]).await
}

async fn with_reach(
    account_id: Uuid,
    permissions: &[&str],
    reaches: &[&str],
) -> laravel::Result<bool> {
    if crate::tenancy::portal_only() {
        return Ok(false);
    }
    let owned = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<String>>();
    // SQL: come `held`, coi soli ruoli di queste portate
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where ra.account_id = $1 and r.reach = any($3)
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
               and ((r.is_system and r.key = 'admin')
                    or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = any($2))))",
    )
    .bind(account_id)
    .bind(owned(permissions))
    .bind(owned(reaches))
    .scalar_one()
    .await
}

/// Le sezioni a cui arrivano questi permessi, per ciò che non ha una persona (lezioni, offerte):
/// `None` se arrivano a tutto l'ente, vuoto se vengono solo da ruoli di gruppo o di chi si segue.
pub async fn sections(
    account_id: Uuid,
    permissions: &[&str],
) -> laravel::Result<Option<Vec<Uuid>>> {
    if crate::tenancy::portal_only() {
        return Ok(Some(vec![]));
    }
    if with_reach(account_id, permissions, &["all"]).await? {
        return Ok(None);
    }
    let asked: Vec<String> = permissions.iter().map(|p| (*p).to_owned()).collect();
    // SQL: come `with_reach`, con la sezione delle assegnazioni
    let sections = crate::sql::query(
        "select distinct ra.section_id
         from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
         where ra.account_id = $1 and r.reach = 'section' and ra.section_id is not null
           and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
           and exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = any($2))",
    )
    .bind(account_id)
    .bind(asked)
    .scalar_all()
    .await?;
    Ok(Some(sections))
}

/// Come `sections`, per una sola offerta.
pub async fn covers_offer(
    account_id: Uuid,
    permissions: &[&str],
    offer: Uuid,
) -> laravel::Result<bool> {
    let Some(sections) = sections(account_id, permissions).await? else {
        return Ok(true);
    };
    db::table("offer")
        .filter(col("id").eq(offer) & col("section_id").is_in(&sections))
        .exists()
        .await
}

/// `person.write` copre il gruppo: chi ha un ruolo limitato non mette nessuno (nemmeno sé) in un
/// gruppo che non è suo, perché far parte di un gruppo allarga chi si vede.
pub async fn covers_group(account_id: Uuid, group: Uuid) -> Result<(), AppError> {
    // SQL: i ruoli di oggi con `person.write` su tutto, sulla sezione del gruppo o sul gruppo
    let covered: bool = crate::sql::query(
        "select exists (
             select 1 from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where ra.account_id = $1
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
               and ((r.is_system and r.key = 'admin')
                    or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = 'person.write'))
               and (r.reach = 'all'
                    or (r.reach = 'group' and ra.standing_group_id = $2)
                    or (r.reach = 'section' and exists (select 1 from standing_group g where g.id = $2 and g.section_id = ra.section_id))))",
    )
    .bind(account_id)
    .bind(group)
    .scalar_one()
    .await?;
    if covered {
        Ok(())
    } else {
        Err(AppError::Forbidden(PERSON_WRITE))
    }
}

/// Chi dà permessi non ne dà più di quanti ne ha.
pub async fn may_give(account_id: Uuid, permissions: &[&str]) -> Result<(), AppError> {
    if is_admin(account_id).await?
        || held(account_id, permissions).await?.len() == permissions.len()
    {
        return Ok(());
    }
    Err(AppError::Forbidden(ROLE_MANAGE))
}

/// Può dare questi ruoli: l'amministratore tutti, gli altri quelli coi soli permessi che hanno.
pub async fn may_give_roles(account_id: Uuid, roles: &[Uuid]) -> Result<(), AppError> {
    if roles.is_empty() || is_admin(account_id).await? {
        return Ok(());
    }
    let system = db::table("role")
        .filter(col("id").is_in(roles) & col("is_system").eq(true))
        .exists()
        .await?;
    let mut given: Vec<String> = db::table("role_permission")
        .filter(col("role_id").is_in(roles))
        .pluck("permission")
        .await?;
    given.sort_unstable();
    given.dedup();
    if system {
        return Err(AppError::Forbidden(ROLE_MANAGE));
    }
    may_give(
        account_id,
        &given.iter().map(String::as_str).collect::<Vec<_>>(),
    )
    .await
}

/// Il permesso viene solo da alcuni dei ruoli dell'account: da qui alla fine della richiesta si
/// vedono solo le persone a cui arrivano quelli. Un ruolo su tutto l'ente non toglie il limite a un
/// altro ruolo.
async fn narrow(account_id: Uuid, permissions: &[&str]) -> laravel::Result<()> {
    let asked: Vec<String> = permissions.iter().map(|p| (*p).to_owned()).collect();
    // SQL: aggregato sui ruoli di oggi; quasi sempre finisce qui, `app_reach_for` costa qualche ms
    let mixed: bool = crate::sql::query(
        "select coalesce(bool_or(not x.gives), false) and not coalesce(bool_or(x.gives and x.reach = 'all'), false)
         from (select r.reach, (r.is_system and r.key = 'admin')
                      or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = any($2)) as gives
               from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
               where ra.account_id = $1
                 and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)) x",
    )
    .bind(account_id)
    .bind(asked.clone())
    .scalar_one()
    .await?;
    if !mixed {
        return Ok(());
    }
    // SQL: intersezione di array con la portata che c'è già (vuota = tutti)
    crate::sql::query(
        "select set_config('app.reach', case
             when n.reach is null then current_setting('app.reach', true)
             when coalesce(current_setting('app.reach', true), '') = '' then n.reach
             else (select coalesce(array_agg(x), '{}')::text from unnest(n.reach::uuid[]) x
                   where x = any(current_setting('app.reach', true)::uuid[])) end, true)
         from (select app_reach_for($1) as reach) n",
    )
    .bind(asked)
    .exec()
    .await?;
    Ok(())
}

/// L'account ha oggi il ruolo di sistema `admin`.
pub async fn is_admin(account_id: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` col join sul ruolo e la validità nel giorno italiano
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where ra.account_id = $1 and r.is_system and r.key = 'admin'
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))",
    )
    .bind(account_id)
    .scalar_one()
    .await
}

/// L'account ha oggi il ruolo `role`.
pub async fn holds_role(account_id: Uuid, role: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` con la validità nel giorno italiano
    crate::sql::query(
        "select exists (
             select 1 from role_assignment ra where ra.account_id = $1 and ra.role_id = $2
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))",
    )
    .bind(account_id)
    .bind(role)
    .scalar_one()
    .await
}

/// I permessi del back-office come policy di Laravel: ogni controllo passa da `authorize`, e un
/// rifiuto risponde 403 col codice dell'errore (`auth.forbidden`, `auth.backoffice_elsewhere`).
pub struct PermissionPolicy;

#[laravel::auth::policy]
impl PermissionPolicy {
    pub async fn grant(
        account: &CurrentAccount,
        permission: &&'static str,
    ) -> laravel::Result<laravel::auth::Access> {
        account.permits(permission).await
    }
}

impl CurrentAccount {
    /// Ogni permesso è un potere del back-office: sui domini senza back-office non vale.
    pub async fn require(&self, permission: &'static str) -> Result<(), AppError> {
        use laravel::auth::Authorizable as _;
        self.authorize(PermissionPolicy::grant, &permission).await?;
        Ok(())
    }
}

impl laravel::auth::Authorizable for CurrentAccount {}

impl CurrentAccount {
    /// Come `permits`, con uno qualsiasi dei permessi; il rifiuto nomina il primo.
    pub async fn permits_any(
        &self,
        permissions: &[&'static str],
    ) -> laravel::Result<laravel::auth::Access> {
        if self.tenant.backoffice && !held(self.id, permissions).await?.is_empty() {
            narrow(self.id, permissions).await?;
            return Ok(laravel::auth::Access::allow());
        }
        self.permits(permissions[0]).await
    }

    /// L'esito per le policy: come `require`, con il codice d'errore come messaggio del rifiuto.
    pub async fn permits(
        &self,
        permission: &'static str,
    ) -> laravel::Result<laravel::auth::Access> {
        use laravel::auth::Access;
        if !self.tenant.backoffice {
            return Ok(Access::deny(AppError::BackofficeElsewhere.code()));
        }
        Ok(if has(self.id, permission).await? {
            narrow(self.id, &[permission]).await?;
            Access::allow()
        } else {
            Access::deny(AppError::Forbidden(permission).code())
        })
    }
}
